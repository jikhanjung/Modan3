//! Writing into the table and among the facts: keys, pointer, clipboard and input method.

use eframe::egui::{
    Event, ImeEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, TouchPhase, vec2,
};
use modan3_study::{Change, Field};

use super::{Desk, Folder, PHOTOS, SCANS, button, compose, modan2_library, press};
use crate::state::Screen;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::COMMAND;

/// Something that the user does, with a name for it.
type Way = (&'static str, fn(&mut Desk));

const GENUS: Field = Field::Value(0);
const PLACE: Field = Field::Value(1);

/// The invented photographs as a table.
fn table() -> Desk {
    let mut desk = Desk::new(Screen::Library);
    desk.app.library.table = true;
    desk.frames(2);
    desk
}

/// The same with more variables than there is room for. The first two are those it has.
fn wide_table() -> Desk {
    let mut desk = table();
    for v in 2..12 {
        change(&mut desk, Change::Add(format!("변수 {v}")));
        let all: Vec<usize> = (0..desk.app.state.set().entries.len()).collect();
        let filled = Change::fill(&format!("값 {v}"), &all, &[Field::Value(v)]);
        change(&mut desk, filled);
    }
    desk.frames(2);
    desk
}

fn change(desk: &mut Desk, change: Change) {
    let set = desk.app.state.set().id;
    let done = desk.app.change(set, change).expect("it can be done");
    assert!(done.is_some());
}

impl Desk {
    /// What the set has in a cell.
    fn cell(&self, entry: usize, field: Field) -> &str {
        self.app.state.set().text(entry, field)
    }

    /// The cell in hand.
    fn hand(&self) -> Option<(usize, Field)> {
        let hand = self.app.library.cells.hand();
        hand.map(|h| (h.entry, h.field))
    }

    fn writing(&self) -> bool {
        self.app.library.cells.writing()
    }

    /// What is in the window now and not only in some frame before.
    fn look(&mut self) {
        self.app.seen.clear();
        self.frames(2);
    }

    fn shown(&mut self, name: &str) -> bool {
        self.look();
        self.app.seen.contains_key(name)
    }

    /// The rows that are seen, from the top.
    fn rows(&mut self) -> Vec<usize> {
        self.look();
        let rows = self.app.seen.iter().filter_map(|(name, at)| {
            let row = name.strip_prefix("row ")?.parse().ok()?;
            Some((at.top(), row))
        });
        let mut rows: Vec<(f32, usize)> = rows.collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// Presses here with Shift or the like.
    fn click_with(&mut self, at: Pos2, modifiers: Modifiers) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true, modifiers)]);
        self.frame(vec![button(at, false, modifiers)]);
        self.frames(2);
    }

    /// What is suggested, with the number of specimens.
    fn offered(&mut self) -> Vec<String> {
        self.look();
        let count = (0..).take_while(|k| self.app.seen.contains_key(&format!("suggestion {k}")));
        let places: Vec<Rect> = count
            .map(|k| self.app.seen[&format!("suggestion {k}")])
            .collect();
        let inside = |place: &Rect| {
            let words = self.shapes.iter().filter_map(|s| match &s.shape {
                eframe::egui::Shape::Text(t) => {
                    let own = place.contains(t.visual_bounding_rect().center());
                    own.then(|| (t.pos.x, t.galley.text().to_owned()))
                }
                _ => None,
            });
            // What is below it is drawn before.
            let mut words: Vec<(f32, String)> = words.collect();
            let mut own = words.split_off(words.len() - 2);
            own.sort_by(|a, b| a.0.total_cmp(&b.0));
            format!("{} {}", own[0].1, own[1].1)
        };
        places.iter().map(inside).collect()
    }
}

const HOLDING: &str = "바로 쓰면 새로 쓰고, Enter를 누르면 고쳐 씁니다.";
const WRITING: &str = "Enter로 넣고 Esc로 그만둡니다.";
const NOTHING: &str = "칸을 눌러 고치세요. 스프레드시트에서 복사한 것도 붙일 수 있습니다.";

#[test]
fn a_cell_is_held_with_one_press_and_then_written_anew() {
    let mut desk = table();
    assert!(desk.says(NOTHING));
    desk.click(desk.at("value 1 3"));
    assert_eq!(desk.hand(), Some((3, PLACE)));
    assert_eq!(desk.app.state.selected(), 3);
    assert!(!desk.writing() && desk.says(HOLDING));
    let before = desk.cell(3, PLACE).to_owned();
    desk.write("새");
    desk.write(" 곳");
    desk.frames(1);
    assert!(desk.writing() && desk.says(WRITING));
    // It goes in when the cell is left.
    assert!(desk.says("새 곳"));
    assert_eq!(desk.cell(3, PLACE), before);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, PLACE), "새 곳");
    assert_eq!(desk.hand(), Some((7, PLACE)));
    assert!(!desk.writing() && desk.says(HOLDING));
}

#[test]
fn a_changed_value_is_seen_in_the_next_frame() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    desk.write("어딘가");
    desk.frames(1);
    desk.frame(vec![press(Key::Enter, NONE)]);
    // In the row, and among the facts of the next one it is not.
    desk.frames(1);
    assert_eq!(desk.texts().filter(|t| *t == "어딘가").count(), 1);
    desk.frame(vec![press(Key::Z, CTRL)]);
    desk.frames(1);
    assert!(!desk.says("어딘가"));
}

#[test]
fn a_cell_is_changed_with_the_cursor_where_it_is_pressed_again() {
    let ways: [Way; 5] = [
        ("again", |desk| {
            desk.click(desk.at("value 1 3"));
            desk.click(start_of(desk));
        }),
        ("twice", |desk| {
            let place = start_of(desk);
            desk.frame(vec![Event::PointerMoved(place)]);
            for pressed in [true, false, true, false] {
                desk.button(place, pressed);
            }
        }),
        // All of it within one frame, when the text has not been drawn as a field yet.
        ("at once", |desk| {
            let place = start_of(desk);
            let mut events = vec![Event::PointerMoved(place)];
            events.extend([true, false, true, false].map(|p| button(place, p, NONE)));
            desk.frame(events);
        }),
        ("enter", |desk| {
            desk.click(desk.at("value 1 3"));
            desk.key(Key::Enter, NONE);
        }),
        ("f2", |desk| {
            desk.click(desk.at("value 1 3"));
            desk.key(Key::F2, NONE);
        }),
    ];
    for (way, act) in ways {
        let mut desk = table();
        act(&mut desk);
        desk.frames(1);
        assert!(desk.writing(), "{way}");
        assert_eq!(desk.hand(), Some((3, PLACE)), "{way}");
        desk.write("X");
        desk.frames(1);
        let pressed = ["again", "twice"].contains(&way);
        let expected = ["문경 가은X", "X문경 가은"][usize::from(pressed)];
        assert!(desk.says(expected), "{way}");
        desk.key(Key::Enter, NONE);
        assert_eq!(desk.cell(3, PLACE), expected, "{way}");
    }
}

/// Two presses with the pointer, however the table moves between them.
fn double_click(desk: &mut Desk, at: Pos2) {
    desk.time += 1.0;
    desk.frame(vec![Event::PointerMoved(at)]);
    for pressed in [true, false, true, false] {
        desk.button(at, pressed);
    }
    desk.frames(1);
}

#[test]
fn the_second_press_of_a_double_click_is_for_the_cell_of_the_first() {
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.write("Aus");
    desk.frames(1);
    // The first press puts that in: the specimen leaves the group, and the rows below go up.
    let place = desk.app.seen["value 1 7"].left_center() + vec2(10.0, 0.0);
    double_click(&mut desk, place);
    assert_eq!(desk.cell(3, GENUS), "Aus");
    assert!(desk.app.seen["row 10"].contains(place));
    assert_eq!(desk.hand(), Some((7, PLACE)));
    assert!(desk.writing());
    // The cursor is where it was pressed.
    desk.write("X");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(7, PLACE), "X문경 가은");
    assert_eq!(desk.cell(10, PLACE), "태백 직운산");
}

#[test]
fn a_double_click_beside_the_cells_opens_the_specimen_that_was_pressed() {
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.write("Aus");
    desk.frames(1);
    let place = desk.app.seen["row 7"].left_center() + vec2(20.0, 0.0);
    double_click(&mut desk, place);
    assert_eq!(desk.app.state.screen, Screen::Landmarks);
    assert_eq!(desk.app.state.selected(), 7);
}

#[test]
fn the_second_press_of_a_double_click_is_for_the_fact_of_the_first() {
    // The first suggestion lies there by then, or nothing at all, or the button below the facts.
    for (name, field, low) in [
        ("fact 1", PLACE, 8.0),
        ("fact note", Field::Note, 0.0),
        ("fact note", Field::Note, 12.0),
    ] {
        let mut desk = Desk::new(Screen::Library);
        // One of two lines, which becomes shorter.
        let long = "Estaingia ".repeat(9);
        change(&mut desk, Change::fill(&long, &[3], &[GENUS]));
        desk.app.state.choose(3);
        desk.look();
        desk.click(desk.at("fact 0"));
        desk.write("Aus");
        desk.frames(1);
        let (own, place) = (desk.cell(3, field).to_owned(), desk.at(name));
        let place = place + vec2(0.0, low);
        double_click(&mut desk, place);
        desk.look();
        assert!(!desk.app.seen[name].contains(place), "{name}");
        assert_eq!(desk.app.seen.contains_key("suggestion 0"), field == PLACE);
        assert_eq!(desk.app.state.screen, Screen::Library);
        assert_eq!(desk.app.seen["edit"].contains(place), low == 12.0);
        assert_eq!(desk.cell(3, GENUS), "Aus");
        assert_eq!(desk.hand(), Some((3, field)), "{name}");
        assert!(desk.writing(), "{name}");
        assert_eq!(desk.cell(3, field), own, "{name}");
    }
}

#[test]
fn the_second_press_of_a_double_click_on_a_fact_does_not_lead_to_the_table() {
    let mut desk = wide_table();
    desk.app.library.table = false;
    desk.app.state.choose(3);
    let words = |desk: &mut Desk, genus: &str| {
        change(desk, Change::fill(genus, &[3], &[GENUS]));
        desk.look();
        desk.app.seen.get("facts in the table").copied()
    };
    let long = "Estaingia ".repeat(9);
    // A window in which the words under the last fact go up with it, and no other fact comes.
    let mut heights = (640..900).step_by(4);
    let (from, to) = heights
        .find_map(|height| {
            desk.size.y = height as f32;
            let [to, from] = ["Aus", &long].map(|genus| words(&mut desk, genus));
            let (to, from) = (to?, from?);
            let shown = desk.app.seen.contains_key("fact 2");
            (shown && from.top() - to.top() == 20.0).then_some((from, to))
        })
        .expect("one of them");
    let place = Pos2::new(from.right() - 8.0, from.top() - 8.0);
    assert!(to.contains(place));
    let fact = (0..12).find(|v| {
        let own = desk.app.seen.get(&format!("fact {v}"));
        own.is_some_and(|own| own.contains(place))
    });
    let field = Field::Value(fact.expect("the last one"));
    desk.click(desk.at("fact 0"));
    desk.write("Aus");
    desk.frames(1);
    double_click(&mut desk, place);
    assert_eq!(desk.cell(3, GENUS), "Aus");
    assert!(!desk.app.library.table && desk.writing());
    assert_eq!(desk.hand(), Some((3, field)));
}

#[test]
fn a_pointer_that_trembles_chooses_one_cell() {
    let to = |desk: &Desk| desk.app.library.cells.hand().map(|h| h.to);
    let mut desk = table();
    // The last row is seen in part only, and comes into view when it is pressed.
    let last = *desk.rows().last().expect("rows");
    let row = desk.app.seen[&format!("row {last}")];
    desk.size.y = row.top() + 14.0 + 40.0;
    desk.look();
    let at = Pos2::new(desk.at(&format!("value 1 {last}")).x, row.top() + 8.0);
    desk.time += 1.0;
    desk.frame(vec![Event::PointerMoved(at)]);
    desk.button(at, true);
    desk.frames(1);
    assert!(desk.app.seen[&format!("row {last}")].bottom() < at.y);
    desk.frame(vec![Event::PointerMoved(at + vec2(0.0, 1.0))]);
    desk.button(at + vec2(0.0, 1.0), false);
    desk.frames(1);
    assert_eq!(to(&desk), Some((last, PLACE)));
    assert!(desk.says(HOLDING));

    // Not at the edge of a cell either. Farther away it is a drag, and then also back again.
    let mut desk = table();
    let cell = desk.app.seen["row 3"];
    let at = Pos2::new(desk.at("value 1 3").x, cell.bottom() - 1.0);
    desk.time += 1.0;
    desk.frame(vec![Event::PointerMoved(at)]);
    desk.button(at, true);
    for (by, row) in [(3.0, 3), (5.0, 7), (2.0, 7), (-2.0, 3)] {
        desk.frame(vec![Event::PointerMoved(at + vec2(0.0, by))]);
        assert_eq!(to(&desk), Some((row, PLACE)), "{by}");
    }
    desk.button(at, false);
    assert_eq!(desk.hand(), Some((3, PLACE)));
}

/// On the left half of the first letter of a value.
fn start_of(desk: &Desk) -> Pos2 {
    desk.app.seen["value 1 3"].left_center() + vec2(10.0, 0.0)
}

#[test]
fn a_press_in_the_text_moves_the_cursor_only() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    desk.key(Key::F2, NONE);
    desk.write("Y");
    desk.click(start_of(&desk));
    assert_eq!(desk.hand(), Some((3, PLACE)));
    assert!(desk.writing());
    desk.write("X");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, PLACE), "X문경 가은Y");
}

#[test]
fn arrows_go_to_the_next_cell_and_with_ctrl_to_the_last_one() {
    let mut desk = table();
    let rows = desk.rows();
    assert_eq!(rows[..4], [0, 1, 3, 7]);
    desk.click(desk.at("name 3"));
    for (key, modifiers, to) in [
        (Key::ArrowRight, NONE, (3, GENUS)),
        (Key::ArrowRight, NONE, (3, PLACE)),
        // The size is no cell.
        (Key::ArrowRight, NONE, (3, Field::Note)),
        (Key::ArrowRight, NONE, (3, Field::Note)),
        (Key::ArrowLeft, NONE, (3, PLACE)),
        (Key::ArrowDown, NONE, (7, PLACE)),
        (Key::ArrowUp, NONE, (3, PLACE)),
        (Key::ArrowLeft, CTRL, (3, Field::Name)),
        (Key::ArrowLeft, NONE, (3, Field::Name)),
        (Key::ArrowRight, CTRL, (3, Field::Note)),
        (Key::ArrowUp, CTRL, (0, Field::Note)),
        (Key::ArrowUp, NONE, (0, Field::Note)),
    ] {
        desk.key(key, modifiers);
        assert_eq!(desk.hand(), Some(to), "after {key:?}");
        assert_eq!(desk.app.state.selected(), to.0);
    }
    desk.key(Key::ArrowDown, CTRL);
    let last = *desk.rows().last().expect("rows");
    assert_eq!(desk.hand(), Some((last, Field::Note)));
    // The cell in hand is in view, above the line at the bottom.
    assert!(desk.app.seen["hand"].bottom() < desk.size.y - 40.0);
    desk.key(Key::ArrowDown, NONE);
    assert_eq!(desk.hand(), Some((last, Field::Note)));
}

#[test]
fn a_held_arrow_goes_through_all_rows_and_the_cell_stays_in_view() {
    let mut desk = table();
    desk.click(desk.at("value 1 0"));
    let mut rows = vec![0];
    for _ in 0..70 {
        // Two within one frame, as when frames take long.
        desk.frame(vec![press(Key::ArrowDown, NONE); 2]);
        let (entry, _) = desk.hand().expect("a cell in hand");
        rows.push(entry);
        desk.frames(1);
        let place = desk.app.seen["hand"];
        assert!(
            place.top() > 210.0 && place.bottom() < desk.size.y - 40.0,
            "{place:?}"
        );
    }
    rows.dedup();
    assert_eq!(rows.len(), 31);
}

#[test]
fn tab_goes_on_to_the_next_row_and_puts_in_what_was_written() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    desk.write("ㄱ");
    desk.key(Key::Tab, NONE);
    assert_eq!(desk.cell(3, PLACE), "ㄱ");
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    assert!(!desk.writing());
    desk.key(Key::Tab, NONE);
    assert_eq!(desk.hand(), Some((7, Field::Name)));
    desk.key(Key::Tab, SHIFT);
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    desk.write("ㄴ");
    desk.key(Key::Tab, SHIFT);
    assert_eq!(desk.cell(3, Field::Note), "ㄴ");
    assert_eq!(desk.hand(), Some((3, PLACE)));
    // Before the first cell and after the last one there is nothing.
    desk.click(desk.at("name 0"));
    desk.key(Key::Tab, SHIFT);
    assert_eq!(desk.hand(), Some((0, Field::Name)));
    desk.key(Key::ArrowDown, CTRL);
    desk.key(Key::ArrowRight, CTRL);
    let last = desk.hand();
    desk.key(Key::Tab, NONE);
    assert_eq!(desk.hand(), last);
}

#[test]
fn enter_and_the_arrows_put_in_and_go_down_or_up() {
    let mut desk = table();
    for (key, modifiers, to) in [
        (Key::Enter, NONE, 7),
        (Key::Enter, SHIFT, 1),
        (Key::ArrowDown, NONE, 7),
        (Key::ArrowUp, NONE, 1),
    ] {
        // Notes have no suggestions that the arrows could go through.
        desk.click(desk.at("note 3"));
        let words = format!("{key:?} {modifiers:?}");
        desk.write(&words);
        desk.key(key, modifiers);
        assert_eq!(desk.cell(3, Field::Note), words);
        assert_eq!(desk.hand(), Some((to, Field::Note)), "{words}");
        assert!(!desk.writing());
    }
    // To the sides they stay in the text.
    desk.click(desk.at("note 3"));
    desk.write("ac");
    desk.key(Key::ArrowLeft, NONE);
    desk.write("b");
    desk.key(Key::ArrowRight, NONE);
    desk.write("d");
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Note), "abcd");
}

#[test]
fn ctrl_and_enter_fill_all_chosen_cells() {
    let mut desk = table();
    desk.click(desk.at("value 1 1"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowRight, SHIFT);
    assert!(desk.says("칸 6개. 쓴 뒤 Ctrl+Enter는 모두 채우기, Delete는 비우기입니다."));
    // Nothing is written yet.
    desk.key(Key::Enter, CTRL);
    assert!(!desk.writing() && !desk.app.state.can_take_back(false));
    desk.write("같은");
    desk.key(Key::Enter, CTRL);
    for entry in [1, 3, 7] {
        for field in [PLACE, Field::Note] {
            assert_eq!(desk.cell(entry, field), "같은");
        }
    }
    assert_ne!(desk.cell(10, PLACE), "같은");
    assert!(!desk.writing());
    assert_eq!(desk.hand(), Some((1, PLACE)));
    // One change, to be taken back at once.
    desk.key(Key::Z, CTRL);
    assert!([1, 3, 7].iter().all(|e| desk.cell(*e, PLACE) != "같은"));
    assert!(!desk.app.state.can_take_back(false));
}

#[test]
fn delete_and_backspace_clear_cells_but_names_stay() {
    for key in [Key::Delete, Key::Backspace] {
        let mut desk = table();
        desk.click(desk.at("name 1"));
        desk.key(key, NONE);
        assert_eq!(desk.cell(1, Field::Name), "KE-002");
        assert!(desk.says("표본에는 이름이 있어야 합니다."));
        desk.key(Key::ArrowDown, SHIFT);
        assert!(!desk.says("표본에는 이름이"));
        desk.key(Key::ArrowRight, SHIFT);
        desk.key(Key::ArrowRight, SHIFT);
        desk.key(key, NONE);
        for entry in [1, 3] {
            assert_eq!((desk.cell(entry, GENUS), desk.cell(entry, PLACE)), ("", ""));
            assert!(desk.cell(entry, Field::Name).starts_with("KE-"));
        }
        assert_ne!(desk.cell(7, PLACE), "");
        // In a text they take away letters.
        desk.click(desk.at("note 7"));
        desk.write("abc");
        desk.key(key, NONE);
        desk.key(Key::Enter, NONE);
        let rest = if key == Key::Delete { "abc" } else { "ab" };
        assert_eq!(desk.cell(7, Field::Note), rest);
    }
}

#[test]
fn a_name_cannot_be_emptied() {
    let mut desk = table();
    desk.click(desk.at("name 3"));
    desk.key(Key::F2, NONE);
    desk.key(Key::A, CTRL);
    desk.key(Key::Backspace, NONE);
    desk.key(Key::Enter, NONE);
    assert!(desk.writing() && desk.says("표본에는 이름이 있어야 합니다."));
    assert_eq!(desk.hand(), Some((3, Field::Name)));
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.cell(3, Field::Name), "KE-004");
    assert!(!desk.says("표본에는 이름이"));
    // Pressed elsewhere the reason is still told.
    desk.key(Key::F2, NONE);
    desk.key(Key::A, CTRL);
    desk.key(Key::Backspace, NONE);
    desk.click(desk.at("name 7"));
    assert_eq!(desk.cell(3, Field::Name), "KE-004");
    assert!(desk.says("표본에는 이름이 있어야 합니다."));
}

#[test]
fn cells_are_copied_cut_and_pasted_as_in_a_spreadsheet() {
    let mut desk = table();
    desk.click(desk.at("name 1"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowRight, CTRL | SHIFT);
    desk.frame(vec![Event::Copy]);
    // Without the size.
    let copied = "KE-002\tEstaingia\t영월 마차리\t\nKE-004\tEstaingia\t문경 가은\t";
    assert_eq!(desk.copied.as_deref(), Some(copied));

    desk.click(desk.at("value 1 1"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.frame(vec![Event::Cut]);
    assert_eq!(desk.copied.as_deref(), Some("영월 마차리\n문경 가은"));
    assert_eq!((desk.cell(1, PLACE), desk.cell(3, PLACE)), ("", ""));

    // To the right and down, in the order of the rows that are shown.
    desk.click(desk.at("value 1 3"));
    desk.frame(vec![Event::Paste("가\t나\r\n다\t라\r\n".to_owned())]);
    desk.frames(1);
    let cells = [(3, PLACE), (3, Field::Note), (7, PLACE), (7, Field::Note)];
    assert_eq!(
        cells.map(|(e, f)| desk.cell(e, f)),
        ["가", "나", "다", "라"]
    );
    assert_eq!(desk.hand(), Some((3, PLACE)));
    assert!(!desk.writing());

    // A single value goes into all that are chosen.
    desk.click(desk.at("value 1 0"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowDown, SHIFT);
    desk.frame(vec![Event::Paste("한 곳".to_owned())]);
    assert_eq!([0, 1, 3].map(|e| desk.cell(e, PLACE)), ["한 곳"; 3]);

    // What finds no place is counted.
    desk.click(desk.at("value 1 0"));
    desk.frame(vec![Event::Paste("a\tb\tc\td\n1\t2\t3\t4".to_owned())]);
    desk.frames(1);
    assert!(desk.says("표에 자리가 없어 칸 4개는 붙이지 않았습니다."));
    assert_eq!((desk.cell(0, PLACE), desk.cell(1, Field::Note)), ("a", "2"));
    desk.key(Key::ArrowDown, NONE);
    assert!(!desk.says("자리가 없어"));
}

#[test]
fn empty_cells_are_pasted_as_they_were_copied() {
    for several in [false, true] {
        let mut desk = table();
        change(&mut desk, Change::clear(&[1], &[PLACE]));
        desk.frames(1);
        desk.click(desk.at("value 1 0"));
        desk.key(Key::ArrowDown, SHIFT);
        desk.frame(vec![Event::Copy]);
        let copied = desk.copied.clone().expect("two cells");
        let first = desk.cell(0, PLACE).to_owned();
        desk.click(desk.at("value 1 3"));
        if several {
            desk.key(Key::ArrowDown, SHIFT);
        }
        desk.frame(vec![Event::Paste(copied)]);
        assert_eq!((desk.cell(3, PLACE), desk.cell(7, PLACE)), (&first[..], ""));
    }
    // The system does not even tell of an empty text.
    let mut desk = table();
    desk.click(desk.at("note 0"));
    desk.frame(vec![Event::Copy]);
    let copied = desk.copied.clone().expect("a cell");
    assert!(!copied.is_empty());
    desk.click(desk.at("value 1 3"));
    desk.frame(vec![Event::Paste(copied)]);
    assert_eq!(desk.cell(3, PLACE), "");
}

/// All that is written in the set.
fn all_of(desk: &Desk) -> String {
    let set = desk.app.state.set();
    let all: Vec<usize> = (0..set.entries.len()).collect();
    let values = (0..set.variables.len()).map(Field::Value);
    let fields: Vec<Field> = values.chain([Field::Name, Field::Note]).collect();
    set.copied(&all, &fields)
}

#[test]
fn what_was_cut_can_be_pasted_again_at_once() {
    let mut desk = table();
    // One that is without a group already, between those that lose theirs.
    change(&mut desk, Change::clear(&[4], &[GENUS]));
    let (before, rows) = (all_of(&desk), desk.rows());
    assert_eq!(rows[..5], [0, 1, 3, 7, 10]);
    desk.click(desk.at("name 3"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowRight, SHIFT);
    for _ in 0..2 {
        desk.frame(vec![Event::Cut]);
        let copied = desk.copied.clone().expect("a block");
        assert_eq!((desk.cell(3, GENUS), desk.cell(7, GENUS)), ("", ""));
        // They stay where they are as long as the hand does.
        assert_eq!(desk.hand(), Some((3, Field::Name)));
        assert_eq!(desk.rows(), rows);
        assert!(desk.says("칸 4개."));
        desk.frame(vec![Event::Paste(copied)]);
        assert_eq!(all_of(&desk), before);
        assert_eq!(desk.hand(), Some((3, Field::Name)));
        assert_eq!(desk.rows(), rows);
    }
    // Then they go to those without a value, and the hand to the cell below.
    let ways: [Way; 3] = [
        ("down", |desk| {
            desk.key(Key::ArrowDown, SHIFT);
            desk.key(Key::ArrowDown, NONE);
        }),
        ("a press", |desk| desk.click(desk.at("name 7"))),
        ("escape", |desk| {
            desk.key(Key::Escape, NONE);
            desk.key(Key::Escape, NONE);
        }),
    ];
    for (way, go) in ways {
        let mut desk = table();
        desk.click(desk.at("value 0 3"));
        desk.frame(vec![Event::Cut]);
        assert_eq!(desk.rows(), rows, "{way}");
        go(&mut desk);
        let hand = [Some((7, GENUS)), Some((7, Field::Name)), None];
        assert!(hand.contains(&desk.hand()), "{way}: {:?}", desk.hand());
        let now = desk.rows();
        assert_eq!(now[..4], [0, 1, 7, 10], "{way}");
    }
    // Not while the hand goes from one of them to the next.
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.frame(vec![Event::Cut]);
    desk.key(Key::ArrowDown, NONE);
    assert_eq!(desk.hand(), Some((7, GENUS)));
    assert_eq!(desk.rows(), rows);
    desk.key(Key::ArrowDown, NONE);
    assert_eq!(desk.hand(), Some((10, GENUS)));
    assert_eq!(desk.rows()[..3], [0, 1, 10]);
    // Something else is pasted: they go to its group.
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.frame(vec![Event::Cut]);
    desk.frame(vec![Event::Paste("Aus".to_owned())]);
    assert_eq!(desk.cell(3, GENUS), "Aus");
    assert_eq!(desk.hand(), Some((7, GENUS)));
    assert_eq!(desk.rows()[..4], [0, 1, 7, 10]);
}

#[test]
fn rows_that_were_cut_stay_also_if_the_window_changes_its_size() {
    let mut desk = table();
    change(&mut desk, Change::clear(&[4], &[GENUS]));
    let (before, rows) = (all_of(&desk), desk.rows());
    desk.click(desk.at("name 3"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::ArrowRight, SHIFT);
    desk.frame(vec![Event::Cut]);
    let copied = desk.copied.clone().expect("a block");
    desk.size.x = 1200.0;
    assert_eq!(desk.rows(), rows);
    assert!(desk.says("칸 4개."));
    desk.frame(vec![Event::Paste(copied)]);
    assert_eq!(all_of(&desk), before);
    assert_eq!(desk.rows(), rows);
}

#[test]
fn rows_that_were_cut_stay_also_if_the_search_does_not_find_them() {
    let mut desk = table();
    change(&mut desk, Change::clear(&[15], &[GENUS]));
    desk.click(desk.at("search"));
    desk.write("문경");
    let rows = desk.rows();
    let (first, last) = (rows[1], rows[3]);
    desk.click(desk.at(&format!("value 1 {last}")));
    desk.click_with(desk.at(&format!("value 1 {first}")), SHIFT);
    desk.write("어딘가");
    desk.key(Key::Enter, CTRL);
    desk.key(Key::ArrowLeft, SHIFT);
    assert!(desk.says("칸 6개."));
    desk.frame(vec![Event::Cut]);
    // The hand leaves one of them.
    desk.key(Key::ArrowDown, SHIFT);
    assert_eq!(desk.rows(), rows);
    assert!(desk.says("칸 4개."));
}

#[test]
fn while_something_is_written_the_clipboard_is_for_the_text() {
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.write("abc");
    desk.key(Key::A, CTRL);
    desk.frame(vec![Event::Cut]);
    assert_eq!(desk.copied.as_deref(), Some("abc"));
    desk.frame(vec![Event::Paste("12".to_owned())]);
    desk.frame(vec![Event::Paste("34".to_owned())]);
    assert!(desk.writing());
    assert_eq!(desk.cell(3, Field::Note), "");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Note), "1234");
}

#[test]
fn a_block_goes_into_columns_that_are_out_of_sight() {
    let mut desk = wide_table();
    desk.size = vec2(1100.0, 700.0);
    desk.look();
    let hidden = |desk: &Desk| !desk.app.seen.contains_key("value 6 3");
    assert!(hidden(&desk));
    desk.click(desk.at("name 3"));
    desk.frame(vec![Event::Paste("n\t0\t1\t2\t3\t4\t5\t6".to_owned())]);
    desk.look();
    assert!(hidden(&desk));
    let own: Vec<&str> = (0..8).map(|v| desk.cell(3, Field::Value(v))).collect();
    assert_eq!(own, ["0", "1", "2", "3", "4", "5", "6", "값 7"]);
}

#[test]
fn the_table_is_taken_back_step_by_step_and_done_again() {
    let mut desk = table();
    assert!(!desk.app.state.can_take_back(false));
    desk.click(desk.at("value 1 3"));
    desk.write("하나");
    desk.key(Key::Enter, NONE);
    desk.write("둘");
    desk.key(Key::Tab, NONE);
    desk.click(desk.at("name 0"));
    let both = |desk: &Desk| [3, 7].map(|e| desk.cell(e, PLACE).to_owned());
    assert_eq!(both(&desk), ["하나", "둘"]);
    desk.key(Key::Z, CTRL);
    assert_eq!(both(&desk), ["하나", "문경 가은"]);
    // Where it was is in hand.
    assert_eq!(desk.hand(), Some((7, PLACE)));
    desk.key(Key::Z, CTRL);
    assert_eq!(both(&desk), ["문경 가은"; 2]);
    assert_eq!(desk.hand(), Some((3, PLACE)));
    desk.key(Key::Z, CTRL);
    desk.key(Key::Y, CTRL);
    assert_eq!(both(&desk), ["하나", "문경 가은"]);
    desk.key(Key::Z, CTRL | SHIFT);
    assert_eq!(both(&desk), ["하나", "둘"]);
    // Also with nothing in hand, and with the buttons.
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.hand(), None);
    desk.key(Key::Z, CTRL);
    assert_eq!(both(&desk), ["하나", "문경 가은"]);
    desk.click(desk.at("undo"));
    assert_eq!(both(&desk), ["문경 가은"; 2]);
    desk.click(desk.at("redo"));
    desk.click(desk.at("redo"));
    assert_eq!(both(&desk), ["하나", "둘"]);
}

#[test]
fn while_something_is_written_only_the_text_is_taken_back() {
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.write("x");
    desk.key(Key::Enter, NONE);
    desk.click(desk.at("note 7"));
    desk.write("ab");
    // The field takes a pause for the end of a step.
    desk.frames(40);
    desk.write("cd");
    desk.frames(2);
    assert!(desk.says("abcd"));
    desk.key(Key::Z, CTRL);
    assert!(desk.says("ab") && !desk.says("abcd"));
    desk.key(Key::Y, CTRL);
    assert!(desk.says("abcd"));
    assert_eq!(desk.cell(3, Field::Note), "x");
    // Not even if nothing is left of it. The text of another cell never comes back.
    for _ in 0..5 {
        desk.key(Key::Z, CTRL);
    }
    assert!(desk.writing());
    assert_eq!(desk.cell(3, Field::Note), "x");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(7, Field::Note), "");
}

#[test]
fn the_button_takes_back_what_was_just_written() {
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.write("x");
    desk.key(Key::Enter, NONE);
    desk.click(desk.at("note 7"));
    desk.write("y");
    desk.frames(1);
    desk.click(desk.at("undo"));
    assert_eq!(
        (desk.cell(3, Field::Note), desk.cell(7, Field::Note)),
        ("x", "")
    );
    desk.click(desk.at("redo"));
    assert_eq!(desk.cell(7, Field::Note), "y");
}

#[test]
fn the_button_is_ready_as_soon_as_something_is_written() {
    // Pressed and let go within one frame, as a touchpad does it, and slowly.
    for quick in [false, true] {
        let press = |desk: &mut Desk, name| {
            let at = desk.at(name);
            if quick {
                tap(desk, at);
            } else {
                desk.click(at);
            }
        };
        let mut desk = table();
        let before = desk.cell(3, PLACE).to_owned();
        desk.click(desk.at("value 1 3"));
        compose(&mut desk, &["ㄱ", "가"], "가");
        desk.frame(vec![step("으")]);
        desk.frame(vec![step("은")]);
        press(&mut desk, "undo");
        desk.frame(late("은"));
        assert_eq!(desk.cell(3, PLACE), before);
        assert!(!desk.app.state.can_take_back(false) && !desk.writing());
        press(&mut desk, "redo");
        assert_eq!(desk.cell(3, PLACE), "가은");

        // What was written comes after all that could be done again.
        press(&mut desk, "undo");
        desk.click(desk.at("note 7"));
        desk.write("neu");
        desk.frames(1);
        press(&mut desk, "redo");
        assert_eq!(
            (desk.cell(3, PLACE), desk.cell(7, Field::Note)),
            (&before[..], "neu")
        );

        // The name of a variable is taken back in the same way.
        let mut desk = table();
        desk.click(desk.at("heading 1"));
        desk.write("곳");
        desk.frames(1);
        press(&mut desk, "undo");
        assert_eq!(desk.app.state.set().variables[1].name, "산지");
        press(&mut desk, "redo");
        assert_eq!(desk.app.state.set().variables[1].name, "곳");
    }
    // It would do nothing if nothing was changed.
    let mut desk = table();
    desk.click(desk.at("note 0"));
    desk.key(Key::F2, NONE);
    assert!(desk.writing() && !desk.app.unfinished());
}

#[test]
fn the_button_takes_nothing_else_back_if_what_was_written_changes_nothing() {
    fn empty(desk: &mut Desk) {
        desk.key(Key::A, CTRL);
        desk.key(Key::Backspace, NONE);
    }
    let nameless = "표본에는 이름이 있어야 합니다.";
    let taken = "같은 이름의 변수가 이미 있습니다.";
    let ways: [(Option<&str>, Way); 10] = [
        (
            Some(nameless),
            ("no name", |desk| {
                desk.click(desk.at("name 7"));
                desk.key(Key::Enter, NONE);
                empty(desk);
            }),
        ),
        (
            None,
            ("a blank", |desk| {
                desk.click(desk.at("value 1 7"));
                desk.key(Key::Enter, NONE);
                desk.write(" ");
            }),
        ),
        (
            None,
            ("the same", |desk| {
                desk.click(desk.at("value 1 7"));
                desk.write("문경 가은");
            }),
        ),
        (
            None,
            ("a suggestion and back", |desk| {
                desk.click(desk.at("value 1 7"));
                desk.key(Key::F2, NONE);
                desk.key(Key::ArrowDown, NONE);
                desk.key(Key::ArrowUp, NONE);
            }),
        ),
        (
            None,
            ("a blank in a fact", |desk| {
                desk.click(desk.at("fact 1"));
                desk.key(Key::End, NONE);
                desk.write(" ");
            }),
        ),
        (
            Some(taken),
            ("a name that is taken", |desk| {
                desk.click(desk.at("heading 1"));
                desk.write("속");
            }),
        ),
        (
            Some("변수에는"),
            ("no name of a variable", |desk| {
                desk.click(desk.at("heading 1"));
                empty(desk);
            }),
        ),
        (
            None,
            ("the same name", |desk| {
                desk.click(desk.at("heading 1"));
                desk.write("산지 ");
            }),
        ),
        (
            Some(taken),
            ("a new name that is taken", |desk| {
                desk.click(desk.at("variables"));
                desk.write("속");
            }),
        ),
        (
            None,
            ("blanks as a new name", |desk| {
                desk.click(desk.at("variables"));
                desk.write("  ");
            }),
        ),
    ];
    for (i, (why, (way, act))) in ways.into_iter().enumerate() {
        // Every other time as short as a touchpad does it.
        let undo = |desk: &mut Desk| {
            let at = desk.at("undo");
            if i % 2 == 0 {
                desk.click(at);
            } else {
                tap(desk, at);
            }
        };
        let mut desk = table();
        change(&mut desk, Change::fill("eins", &[0], &[Field::Note]));
        desk.frames(1);
        let before = all_of(&desk);
        act(&mut desk);
        desk.frames(1);
        undo(&mut desk);
        assert!(all_of(&desk) == before, "{way}");
        assert!(!desk.app.unfinished() && !desk.writing(), "{way}");
        assert!(!desk.app.state.can_take_back(true), "{way}");
        // The reason is still to be read.
        assert!(why.is_none_or(|why| desk.says(why)), "{way}");
        // The next time it is for the change before.
        undo(&mut desk);
        assert_eq!(desk.cell(0, Field::Note), "", "{way}");
    }
    // Something else was pressed than the button: then the keys are for the change before.
    let mut desk = table();
    change(&mut desk, Change::fill("eins", &[0], &[Field::Note]));
    desk.click(desk.at("name 7"));
    desk.key(Key::F2, NONE);
    empty(&mut desk);
    desk.click(desk.at("name 3"));
    desk.key(Key::Z, CTRL);
    assert_eq!(desk.cell(0, Field::Note), "");
}

#[test]
fn a_cell_that_is_only_open_is_nothing_to_take_back() {
    let ways: [Way; 4] = [
        // Enter goes on to the next fact, which is open then.
        ("enter among the facts", |desk| {
            desk.click(desk.written("도판"));
            desk.click(desk.at("fact 0"));
            desk.write("Aus");
            desk.key(Key::Enter, NONE);
        }),
        ("a fact", |desk| {
            desk.click(desk.at("value 0 3"));
            desk.write("Aus");
            desk.click(desk.at("fact 1"));
        }),
        ("f2", |desk| {
            desk.click(desk.at("value 0 3"));
            desk.write("Aus");
            desk.key(Key::Enter, NONE);
            desk.key(Key::F2, NONE);
        }),
        ("another place in it", |desk| {
            desk.click(desk.at("value 0 3"));
            desk.write("Aus");
            desk.key(Key::Tab, NONE);
            desk.key(Key::F2, NONE);
            desk.key(Key::Home, NONE);
            desk.key(Key::ArrowRight, NONE);
        }),
    ];
    for (way, act) in ways {
        for press in PRESSES {
            let mut desk = table();
            let before = all_of(&desk);
            act(&mut desk);
            assert!(desk.writing() && all_of(&desk) != before, "{way}");
            let at = desk.at("undo");
            press(&mut desk, at);
            assert!(all_of(&desk) == before && !desk.writing(), "{way}");
            assert!(!desk.app.state.can_take_back(false), "{way}");
        }
    }
}

#[test]
fn undo_takes_back_the_name_that_went_in_with_the_same_press() {
    let taken = Some("같은 이름의 변수가 이미 있습니다.");
    // What is typed for a new variable and for the first one: one of them goes in.
    for (new, name, why) in [
        ("산지", "x", taken),
        ("  ", "x", None),
        ("채집자", "산지", taken),
        ("채집자", " ", Some("변수에는")),
    ] {
        for press in PRESSES {
            let mut desk = table();
            change(&mut desk, Change::fill("eins", &[0], &[Field::Note]));
            desk.click(desk.at("variables"));
            desk.write(new);
            desk.click(desk.at("name of variable 0"));
            desk.key(Key::A, CTRL);
            desk.write(name);
            desk.frames(1);
            let at = desk.at("undo");
            press(&mut desk, at);
            assert_eq!(names(&desk), ["속", "산지"], "{new} and {name}");
            assert!(why.is_none_or(|why| desk.says(why)), "{new} and {name}");
            assert_eq!(desk.cell(0, Field::Note), "eins", "{new} and {name}");
            assert!(desk.app.state.can_take_back(true), "{new} and {name}");
        }
    }
}

#[test]
fn what_can_be_done_again_stays_while_a_name_is_typed() {
    for (key, modifiers) in [(Key::Y, CTRL), (Key::Z, CTRL | SHIFT)] {
        let mut desk = table();
        desk.click(desk.at("note 3"));
        desk.write("x");
        desk.key(Key::Enter, NONE);
        desk.key(Key::Z, CTRL);
        desk.key(Key::Escape, NONE);
        desk.click(desk.at("variables"));
        desk.write("채집자");
        // To the button beside it, or else the keys are for the name.
        desk.key(Key::Tab, NONE);
        desk.key(key, modifiers);
        assert_eq!(names(&desk), ["속", "산지"]);
        // The name is still there, and nothing is done again as long as it is.
        assert!(desk.shown("new variable") && desk.says("채집자"));
        assert_eq!(desk.cell(3, Field::Note), "");
        for _ in 0..2 {
            desk.key(Key::Escape, NONE);
        }
        assert!(!desk.shown("new variable"));
        desk.key(key, modifiers);
        assert_eq!(desk.cell(3, Field::Note), "x");
    }
}

/// How the button of the pointer is pressed: slowly, or as short as a touchpad does it.
const PRESSES: [fn(&mut Desk, Pos2); 2] = [Desk::click, tap];

/// A press that is over before the next frame.
fn tap(desk: &mut Desk, at: Pos2) {
    desk.time += 1.0;
    desk.frame(vec![Event::PointerMoved(at)]);
    desk.frame(vec![button(at, true, NONE), button(at, false, NONE)]);
    desk.frames(2);
}

#[test]
fn what_is_taken_back_is_in_hand_however_short_the_button_was_pressed() {
    let mut desk = table();
    change(&mut desk, Change::fill("eins", &[3], &[Field::Note]));
    desk.click(desk.at("search"));
    let last = desk.cell(59, Field::Name).to_owned();
    desk.write(&last);
    assert_eq!(desk.rows(), [59]);
    for (name, note) in [("undo", ""), ("redo", "eins")] {
        let at = desk.at(name);
        tap(&mut desk, at);
        assert_eq!(desk.cell(3, Field::Note), note);
        assert_eq!(desk.hand(), Some((3, Field::Note)));
        assert!(desk.rows().contains(&3));
        desk.key(Key::Escape, NONE);
        assert_eq!(desk.rows(), [59]);
    }
}

#[test]
fn escape_discards_then_leaves_one_cell_and_then_none() {
    let mut desk = table();
    desk.click(desk.at("value 1 1"));
    desk.key(Key::ArrowDown, SHIFT);
    desk.write("weg");
    desk.key(Key::Escape, NONE);
    assert!(!desk.writing() && !desk.says("weg"));
    assert_eq!(desk.cell(1, PLACE), "영월 마차리");
    assert!(desk.says("칸 2개."));
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.hand(), Some((1, PLACE)));
    assert!(desk.says(HOLDING));
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.hand(), None);
    assert!(desk.says(NOTHING));
    // From there a key takes a cell of the same specimen in hand, and nothing else happens.
    for key in [Key::ArrowDown, Key::Enter, Key::F2] {
        desk.key(key, NONE);
        assert_eq!(desk.hand(), Some((1, Field::Name)), "{key:?}");
        assert!(!desk.writing());
        assert_eq!(desk.app.state.screen, Screen::Library);
        desk.key(Key::Escape, NONE);
        assert_eq!(desk.hand(), None);
    }
}

#[test]
fn keys_that_take_words_away_do_nothing_to_a_cell_that_is_only_held() {
    let ctrl = Modifiers::CTRL | CTRL;
    for key in [Key::W, Key::K, Key::U, Key::H] {
        let mut desk = table();
        let before = all_of(&desk);
        desk.click(desk.at("value 1 3"));
        desk.key(key, ctrl);
        assert!(!desk.writing(), "{key:?}");
        assert_eq!(desk.hand(), Some((3, PLACE)));
        desk.click(desk.at("value 1 7"));
        assert!(all_of(&desk) == before, "{key:?}");
        assert!(!desk.app.state.can_take_back(false), "{key:?}");
    }
    // In a text they do what they do in every field.
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.write("ab cd");
    desk.key(Key::W, ctrl);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Note), "ab");
}

#[test]
fn home_end_and_the_page_keys_go_far() {
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.key(Key::End, NONE);
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    desk.key(Key::Home, NONE);
    assert_eq!(desk.hand(), Some((3, Field::Name)));
    let seen = desk.rows();
    desk.key(Key::PageDown, NONE);
    let (below, _) = desk.hand().expect("a cell");
    // About as many rows as are seen.
    let place = seen.iter().position(|i| *i == below).unwrap_or(seen.len());
    assert!(place + 3 >= seen.len(), "{below} in {seen:?}");
    assert!(desk.shown(&format!("name {below}")));
    desk.key(Key::PageUp, NONE);
    assert_eq!(desk.hand(), Some((3, Field::Name)));
    // With Shift all cells up to there are chosen.
    desk.key(Key::End, SHIFT);
    assert_eq!(desk.hand(), Some((3, Field::Name)));
    assert!(desk.says("칸 4개."));
}

#[test]
fn a_long_text_can_be_read_while_it_is_written() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    let held = desk.app.seen["hand"];
    let long = "강원도 태백시 직운산 능선 아래쪽의 셋째 노두";
    desk.write(long);
    desk.frames(2);
    let wide = desk.app.seen["hand"];
    assert_eq!(wide.left(), held.left());
    assert!(wide.width() > held.width() + 100.0);
    let row = desk.app.seen["row 3"];
    assert!(wide.right() <= row.right());
    // Pressed where it lies over the next cells it is still this cell.
    desk.click(wide.right_center() - vec2(12.0, 0.0));
    assert!(desk.writing() && desk.hand() == Some((3, PLACE)));
    desk.key(Key::Escape, NONE);
    desk.frames(2);
    assert_eq!(desk.app.seen["hand"], held);
    // The cells beside it have their places again.
    desk.click(desk.at("note 3"));
    assert_eq!(desk.hand(), Some((3, Field::Note)));
}

#[test]
fn a_refused_name_is_told_before_the_list_closes() {
    let why = "같은 이름의 변수가 이미 있습니다.";
    let refused = |desk: &mut Desk| {
        desk.click(desk.at("heading 1"));
        desk.key(Key::A, CTRL);
        desk.write("속");
    };
    let place = |desk: &Desk| desk.app.state.set().variables[1].name.clone();
    // The first press beside it says why, the next one closes it.
    let mut desk = table();
    refused(&mut desk);
    desk.click(desk.at("name 1"));
    assert!(desk.shown("new variable") && desk.says(why));
    assert_eq!(
        (desk.hand(), place(&desk)),
        (Some((1, Field::Name)), "산지".into())
    );
    desk.click(desk.at("name 3"));
    assert!(!desk.shown("new variable") && !desk.says(why));
    // So do the words that open it.
    refused(&mut desk);
    desk.click(desk.at("variables"));
    assert!(desk.shown("new variable") && desk.says(why));
    desk.click(desk.at("variables"));
    assert!(!desk.shown("new variable"));
    // Where the list cannot stay it is said at the top.
    refused(&mut desk);
    desk.click(desk.at(&format!("set {SCANS}")));
    assert_eq!(desk.app.state.set, SCANS);
    assert!(!desk.shown("new variable") && desk.says(why));
    assert!(desk.app.notice.is_some());
}

/// The names of all variables.
fn names(desk: &Desk) -> Vec<&str> {
    let all = desk.app.state.set().variables.iter();
    all.map(|v| v.name.as_str()).collect()
}

#[test]
fn undo_in_the_name_of_a_variable_never_brings_the_name_of_another_one() {
    let ways: [Way; 3] = [
        ("removed", |desk| desk.click(desk.at("지우기 0"))),
        ("down", |desk| desk.click(desk.at("아래로 0"))),
        ("up", |desk| desk.click(desk.at("위로 1"))),
    ];
    for (way, act) in ways {
        let mut desk = table();
        // The keyboard is in the name of the first one.
        desk.click(desk.at("heading 0"));
        act(&mut desk);
        desk.click(desk.at("name of variable 0"));
        desk.key(Key::Z, CTRL);
        desk.click(desk.written("이름"));
        assert_eq!(names(&desk)[0], "산지", "{way}");
    }
    // What was typed in it can still be taken back.
    let mut desk = table();
    desk.click(desk.at("variables"));
    desk.click(desk.at("name of variable 0"));
    desk.frames(40);
    desk.write("x");
    desk.frames(1);
    assert!(desk.app.unfinished());
    desk.key(Key::Z, CTRL);
    assert!(!desk.app.unfinished());
}

#[test]
fn a_variable_comes_back_also_if_a_name_was_being_typed() {
    for quick in [false, true] {
        for field in ["name of variable 0", "new variable"] {
            let mut desk = table();
            let before = all_of(&desk);
            desk.click(desk.at("variables"));
            desk.click(desk.at("지우기 1"));
            desk.look();
            desk.click(desk.at(field));
            desk.write("x");
            desk.look();
            let back = desk.at("variable back");
            if quick {
                tap(&mut desk, back);
            } else {
                desk.click(back);
            }
            assert_eq!(names(&desk), ["속", "산지"], "{field}");
            assert!(all_of(&desk) == before, "{field}");
            // What was typed is given up.
            desk.click(desk.at("name 10"));
            assert!(!desk.shown("new variable"), "{field}");
            assert_eq!(names(&desk), ["속", "산지"], "{field}");
        }
    }
}

#[test]
fn a_variable_comes_back_also_if_a_cell_was_being_written_in() {
    let ways: [Way; 4] = [
        ("typed", |desk| {
            desk.click(desk.at("name 10"));
            desk.write("x");
        }),
        ("only opened", |desk| {
            desk.click(desk.at("name 10"));
            desk.key(Key::F2, NONE);
        }),
        ("only held", |desk| desk.click(desk.at("name 10"))),
        ("a fact", |desk| {
            desk.click(desk.at("fact 0"));
            desk.write("x");
        }),
    ];
    for (way, act) in ways {
        for press in PRESSES {
            let mut desk = table();
            let before = all_of(&desk);
            desk.click(desk.at("variables"));
            desk.click(desk.at("지우기 1"));
            // The list stays once, since that name is taken.
            desk.click(desk.at("new variable"));
            desk.write("속");
            act(&mut desk);
            desk.look();
            assert!(desk.hand().is_some(), "{way}");
            let back = desk.at("variable back");
            press(&mut desk, back);
            assert_eq!(names(&desk), ["속", "산지"], "{way}");
            assert!(all_of(&desk) == before && !desk.writing(), "{way}");
        }
    }
}

#[test]
fn the_name_of_a_new_variable_goes_in_when_the_list_closes() {
    let typed = || {
        let mut desk = table();
        desk.click(desk.at("variables"));
        desk.write("채집자");
        desk.frames(1);
        desk
    };
    let ways: [Way; 5] = [
        ("a cell", |desk| desk.click(desk.at("name 10"))),
        ("the words", |desk| desk.click(desk.at("variables"))),
        ("the sheet", |desk| desk.click(desk.written("도판"))),
        ("the sheet at once", |desk| {
            let at = desk.written("도판");
            tap(desk, at);
        }),
        ("another set", |desk| {
            desk.click(desk.at(&format!("set {SCANS}")));
        }),
    ];
    for (way, go) in ways {
        let mut desk = typed();
        go(&mut desk);
        assert!(!desk.shown("new variable"), "{way}");
        let all = &desk.app.state.sets[PHOTOS].variables;
        let last = all.last().map(|v| v.name.as_str());
        assert_eq!((all.len(), last), (3, Some("채집자")), "{way}");
        assert_eq!(desk.app.state.sets[SCANS].variables.len(), {
            let desk = table();
            desk.app.state.sets[SCANS].variables.len()
        });
    }
    // Undo takes it back like all that is being written, and redo brings it.
    let mut desk = typed();
    desk.click(desk.at("undo"));
    assert_eq!(names(&desk).len(), 2);
    desk.click(desk.at("redo"));
    assert_eq!(names(&desk), ["속", "산지", "채집자"]);
    // It was a name before, and not one that is only typed.
    desk.click(desk.at("variables"));
    desk.key(Key::Z, CTRL);
    desk.click(desk.at("name 10"));
    assert!(!desk.shown("new variable"));
    // Blanks are no name. Escape gives it up, also if the keyboard is elsewhere by then.
    let ways: [Way; 3] = [
        ("blanks", |desk| {
            desk.write("  ");
            desk.click(desk.at("name 10"));
        }),
        ("escape", |desk| {
            desk.write("x");
            desk.key(Key::Escape, NONE);
            desk.key(Key::Escape, NONE);
        }),
        ("escape later", |desk| {
            desk.write("x");
            desk.click(desk.at("위로 0"));
            desk.key(Key::Escape, NONE);
        }),
    ];
    for (way, act) in ways {
        let mut desk = table();
        desk.click(desk.at("variables"));
        act(&mut desk);
        assert!(!desk.shown("new variable"), "{way}");
        assert_eq!(names(&desk).len(), 2, "{way}");
    }
}

#[test]
fn a_refused_name_leaves_nothing_of_the_letter_that_was_being_composed() {
    let why = "같은 이름의 변수가 이미 있습니다.";
    for field in ["name of variable 0", "new variable"] {
        let mut desk = table();
        desk.click(desk.at("variables"));
        desk.click(desk.at(field));
        desk.key(Key::A, CTRL);
        compose(&mut desk, &["ㅅ", "산"], "산");
        desk.frame(vec![step("지")]);
        let at = desk.written("이름");
        desk.time += 1.0;
        desk.frame(vec![Event::PointerMoved(at)]);
        // The letter comes once more after the press.
        let mut events = vec![button(at, true, NONE)];
        events.extend(late("지"));
        desk.frame(events);
        desk.frames(1);
        desk.button(at, false);
        desk.frames(2);
        assert_eq!(names(&desk), ["속", "산지"], "{field}");
        assert!(desk.shown("new variable") && desk.says(why), "{field}");
        desk.click(desk.at("name 10"));
        assert!(!desk.shown("new variable"), "{field}");
        assert_eq!(names(&desk), ["속", "산지"], "{field}");
    }
}

#[test]
fn a_new_name_that_is_refused_keeps_the_list_open_once() {
    let why = "같은 이름의 변수가 이미 있습니다.";
    for name in ["name 10", "variables"] {
        let mut desk = table();
        desk.click(desk.at("variables"));
        desk.write("산지");
        desk.click(desk.at(name));
        assert!(desk.shown("new variable") && desk.says(why), "{name}");
        desk.click(desk.at(name));
        assert!(!desk.shown("new variable") && !desk.says(why), "{name}");
        assert_eq!(names(&desk).len(), 2);
    }
    // Where the list cannot stay it is said at the top.
    let mut desk = table();
    desk.click(desk.at("variables"));
    desk.write("산지");
    desk.click(desk.at(&format!("set {SCANS}")));
    assert!(!desk.shown("new variable") && desk.says(why));
}

#[test]
fn a_heading_does_not_hide_why_a_name_was_refused() {
    let why = "같은 이름의 변수가 이미 있습니다.";
    for field in ["name of variable 0", "new variable"] {
        for press in PRESSES {
            let mut desk = table();
            desk.click(desk.at("variables"));
            desk.click(desk.at(field));
            desk.key(Key::A, CTRL);
            desk.write("산지");
            desk.frames(1);
            let at = desk.at("heading 0");
            press(&mut desk, at);
            assert!(desk.shown("new variable") && desk.says(why), "{field}");
            assert_eq!(names(&desk), ["속", "산지"], "{field}");
            // The heading leads to its name all the same.
            desk.write("x");
            desk.frames(1);
            assert!(!desk.says(why), "{field}");
            desk.click(desk.at("name 10"));
            assert!(!desk.shown("new variable"), "{field}");
            assert_eq!(names(&desk), ["x", "산지"], "{field}");
        }
    }
}

#[test]
fn a_note_of_several_lines_is_not_changed_by_looking_at_it() {
    let ways: [Way; 6] = [
        ("enter in the table", |desk| {
            desk.click(desk.at("note 3"));
            desk.key(Key::Enter, NONE);
            desk.key(Key::Enter, NONE);
        }),
        ("a press in the table", |desk| {
            desk.click(desk.at("note 3"));
            desk.key(Key::F2, NONE);
            desk.click(desk.at("name 7"));
        }),
        ("a double click", |desk| {
            double_click(desk, desk.at("note 3"));
            desk.click(desk.at("search"));
        }),
        ("enter in the facts", |desk| {
            desk.click(desk.at("fact note"));
            desk.key(Key::Enter, NONE);
        }),
        ("through the facts", |desk| {
            desk.click(desk.at("fact 0"));
            for _ in 0..3 {
                desk.key(Key::Enter, NONE);
            }
        }),
        ("a press beside the facts", |desk| {
            desk.click(desk.at("fact note"));
            desk.click(desk.at("name 7"));
        }),
    ];
    let note = "왼쪽 부서짐\n재측정 필요\n";
    for (way, act) in ways {
        let mut desk = table();
        desk.app.state.sets[PHOTOS].entries[3].note = note.to_owned();
        change(&mut desk, Change::fill("eins", &[0], &[Field::Note]));
        change(&mut desk, Change::fill("zwei", &[1], &[Field::Note]));
        desk.app.take_back(false);
        desk.app.state.choose(3);
        desk.frames(2);
        act(&mut desk);
        desk.frames(1);
        assert!(!desk.writing(), "{way}");
        assert_eq!(desk.cell(3, Field::Note), note, "{way}");
        // Undo and redo are as they were.
        desk.app.take_back(true);
        assert_eq!(desk.cell(1, Field::Note), "zwei", "{way}");
        desk.app.take_back(false);
        desk.app.take_back(false);
        assert_eq!(desk.cell(0, Field::Note), "", "{way}");
    }
}

#[test]
fn several_cells_are_chosen_with_the_pointer() {
    let mut desk = table();
    let to = desk.at("value 1 10") - desk.at("name 1");
    desk.drag(desk.at("name 1"), to);
    assert_eq!(desk.hand(), Some((1, Field::Name)));
    // Four rows with three cells.
    assert!(desk.says("칸 12개. 쓴 뒤 Ctrl+Enter는 모두 채우기, Delete는 비우기입니다."));
    desk.click_with(desk.at("note 3"), SHIFT);
    assert!(desk.says("칸 8개."));
    assert_eq!(desk.hand(), Some((1, Field::Name)));
    // Back to one of them, and only then the text.
    desk.click(desk.at("name 1"));
    assert!(!desk.writing() && desk.says(HOLDING));
    desk.click(desk.at("name 1"));
    assert!(desk.writing());
    // With nothing in hand there is nothing to begin at.
    desk.key(Key::Escape, NONE);
    desk.key(Key::Escape, NONE);
    desk.click_with(desk.at("note 3"), SHIFT);
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    assert!(desk.says(HOLDING));
}

#[test]
fn a_drag_past_the_last_row_brings_more_rows() {
    let mut desk = table();
    let rows = desk.rows();
    let from = desk.at("value 1 1");
    let to = Pos2::new(from.x, desk.size.y - 10.0);
    desk.frame(vec![Event::PointerMoved(from)]);
    desk.button(from, true);
    desk.frame(vec![Event::PointerMoved(to)]);
    desk.frames(20);
    desk.button(to, false);
    let now = desk.rows();
    assert!(!now.contains(&rows[1]) && now[0] != rows[0]);
    // It has stopped.
    desk.frames(10);
    assert_eq!(desk.rows(), now);
    assert_eq!(desk.hand(), Some((1, PLACE)));
    assert!(desk.says("쓴 뒤 Ctrl+Enter는 모두 채우기"));
}

#[test]
fn suggestions_are_the_other_values_and_the_most_frequent_first() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    assert!(desk.offered().is_empty());
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.offered(), ["영월 마차리 22", "태백 직운산 17"]);
    desk.key(Key::Escape, NONE);
    assert!(desk.offered().is_empty());

    // First those that begin with it, then those that have it in them.
    change(&mut desk, Change::fill("직운산 남쪽", &[20], &[PLACE]));
    desk.write("직");
    assert_eq!(desk.offered(), ["직운산 남쪽 1", "태백 직운산 16"]);
    desk.write("운산 남");
    assert_eq!(desk.offered(), ["직운산 남쪽 1"]);
    // Nothing if it would change nothing, or if nothing is like it.
    desk.write("쪽");
    assert!(desk.offered().is_empty());
    desk.write("x");
    assert!(desk.offered().is_empty());
    desk.key(Key::Escape, NONE);
    // Notes and names have none.
    desk.click(desk.at("note 3"));
    desk.key(Key::F2, NONE);
    assert!(desk.offered().is_empty());
}

#[test]
fn not_more_than_seven_suggestions() {
    let mut desk = table();
    for i in 20..32 {
        change(&mut desk, Change::fill(&format!("곳 {i}"), &[i], &[PLACE]));
    }
    desk.click(desk.at("value 1 3"));
    desk.key(Key::F2, NONE);
    assert_eq!(desk.offered().len(), 7);
}

#[test]
fn a_suggestion_goes_in_only_if_it_is_picked() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    desk.write("태");
    assert_eq!(desk.offered(), ["태백 직운산 17"]);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, PLACE), "태");

    // With the arrows, and beyond the last one it is again what was written.
    assert_eq!(desk.hand(), Some((7, PLACE)));
    desk.write("영");
    desk.key(Key::ArrowDown, NONE);
    assert_eq!(desk.hand(), Some((7, PLACE)));
    assert_eq!(desk.app.state.set().text(7, PLACE), "문경 가은");
    desk.key(Key::ArrowDown, NONE);
    desk.write("X");
    assert!(desk.says("영X"));
    desk.key(Key::Escape, NONE);
    desk.write("영");
    desk.key(Key::ArrowUp, NONE);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(7, PLACE), "영월 마차리");
    assert_eq!(desk.hand(), Some((10, PLACE)));

    // With the pointer.
    desk.key(Key::F2, NONE);
    desk.look();
    let at = desk.at("suggestion 1");
    let below = desk.app.state.selected();
    desk.click(at);
    assert_eq!(desk.app.state.selected(), below);
    assert_eq!(desk.cell(10, PLACE), "문경 가은");
    assert!(!desk.writing());
}

#[test]
fn a_specimen_goes_to_its_new_group_and_the_hand_to_the_cell_below() {
    let mut desk = table();
    let rows = desk.rows();
    let signs = |desk: &Desk| -> Vec<Option<usize>> {
        let set = desk.app.state.set();
        let sign = |i| desk.app.sign_of(i, Some(0)).and_then(|s| s.sign);
        (0..set.entries.len()).map(sign).collect()
    };
    let before = signs(&desk);
    let top = desk.app.seen["row 3"].top();
    desk.click(desk.at("value 0 3"));
    desk.write("Aus");
    // While it is written nothing moves.
    assert_eq!(desk.rows(), rows);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, GENUS), "Aus");
    assert_eq!(desk.hand(), Some((7, GENUS)));
    let now = desk.rows();
    assert!(!now[..6].contains(&3));
    assert!((desk.app.seen["row 7"].top() - top).abs() < 40.0);
    // The others keep their marks, and the new value has one that was free.
    let after = signs(&desk);
    let free = after[3].expect("a mark");
    assert!(!before.contains(&Some(free)));
    let others = |all: &[Option<usize>]| [&all[..3], &all[4..]].concat();
    assert_eq!(others(&before), others(&after));

    // To the group of others, for several at once.
    desk.key(Key::ArrowDown, SHIFT);
    desk.key(Key::Delete, NONE);
    assert_eq!((desk.cell(7, GENUS), desk.cell(10, GENUS)), ("", ""));
    assert_eq!(desk.hand(), Some((12, GENUS)));
    desk.key(Key::Z, CTRL);
    assert_eq!(desk.hand(), Some((7, GENUS)));
    let place = desk.app.seen["hand"];
    assert!(place.top() > 210.0 && place.bottom() < desk.size.y - 40.0);
}

#[test]
fn along_its_row_the_hand_stays_with_the_specimen() {
    let mut desk = table();
    desk.click(desk.at("value 0 3"));
    desk.write("Aus");
    desk.key(Key::Tab, NONE);
    assert_eq!(desk.hand(), Some((3, PLACE)));
    desk.frames(2);
    let place = desk.app.seen["hand"];
    assert!(place.top() > 210.0 && place.bottom() < desk.size.y - 40.0);
}

#[test]
fn the_variable_that_sorts_stays_even_if_its_values_make_no_groups() {
    let mut desk = table();
    assert_eq!(desk.app.sorting(), Some(0));
    let all: Vec<usize> = (0..60).collect();
    change(&mut desk, Change::clear(&all, &[GENUS]));
    desk.frames(2);
    assert_eq!(desk.app.sorting(), Some(0));
    assert!(desk.says("값 없음"));
    let choice = desk.app.seen["grouping"];
    // It can be chosen as long as it is. Another one is chosen, and it is gone.
    let labels = |desk: &Desk| {
        let inside = |t: &&str| *t == "속";
        desk.texts().filter(inside).count()
    };
    let with = labels(&desk);
    // The labels are as wide as their words: this is the one in the middle.
    desk.click(choice.center());
    desk.frames(2);
    assert_eq!(labels(&desk), with - 1);
    assert_ne!(desk.app.sorting(), Some(0));
}

#[test]
fn a_row_stays_as_long_as_the_hand_is_on_it() {
    let mut desk = table();
    desk.click(desk.at("search"));
    desk.write("문경");
    let found = desk.rows();
    desk.click(desk.at("value 1 3"));
    desk.write("어딘가");
    desk.key(Key::Tab, NONE);
    assert_eq!(desk.cell(3, PLACE), "어딘가");
    assert_eq!(desk.rows(), found);
    desk.key(Key::ArrowDown, NONE);
    let rest: Vec<usize> = found.iter().copied().filter(|e| *e != 3).collect();
    assert_eq!(
        desk.rows()[..rest.len().min(10)],
        rest[..rest.len().min(10)]
    );
}

#[test]
fn what_was_written_goes_in_wherever_one_goes() {
    let ways: [Way; 11] = [
        ("another cell", |d| d.click(d.at("name 7"))),
        ("a picture of a row", |d| {
            d.click(d.app.seen["row 7"].left_center() + vec2(20.0, 0.0));
        }),
        ("the heading", |d| d.click(d.written("이름"))),
        ("the search", |d| d.click(d.at("search"))),
        ("the picture", |d| d.click(d.at("portrait"))),
        ("a fact", |d| d.click(d.at("fact 0"))),
        ("the landmarks", |d| d.click(d.written("랜드마크"))),
        ("the shapes", |d| d.click(d.written("형상 공간"))),
        ("another set", |d| d.click(d.at(&format!("set {SCANS}")))),
        ("the sheet", |d| d.click(d.written("도판"))),
        ("the variables", |d| d.click(d.at("variables"))),
    ];
    for (way, go) in ways {
        let mut desk = table();
        desk.click(desk.at("note 3"));
        desk.write("여기");
        desk.frames(1);
        go(&mut desk);
        let note = |desk: &Desk| desk.app.state.sets[PHOTOS].entries[3].note.clone();
        assert_eq!(note(&desk), "여기", "{way}");
        // It is one change.
        assert!(desk.app.state.can_take_back(false), "{way}");
        desk.app.take_back(false);
        assert_eq!(note(&desk), "", "{way}");
        assert!(!desk.app.state.can_take_back(false), "{way}");
    }
}

/// As the input method sends it when something is pressed while it composes: the letter that was
/// composed comes once more after the press.
fn late(word: &str) -> Vec<Event> {
    let nothing = ImeEvent::Preedit {
        text: String::new(),
        active_range_chars: None,
    };
    vec![
        Event::Ime(nothing),
        Event::Ime(ImeEvent::Commit(word.to_owned())),
    ]
}

fn step(word: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: word.to_owned(),
        active_range_chars: None,
    })
}

#[test]
fn korean_begins_with_its_first_letter_in_a_cell_that_is_held() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    // The system is told of the field in every frame, or else it would begin anew.
    desk.frames(1);
    assert!(desk.composing);
    compose(&mut desk, &["ㅌ", "태"], "태");
    assert!(desk.composing && desk.writing());
    // What is still being composed finds suggestions already.
    desk.frame(vec![step("ㅂ")]);
    desk.frame(vec![step("배")]);
    assert_eq!(desk.offered(), ["태백 직운산 17"]);
    desk.frame(vec![Event::Ime(ImeEvent::Commit("백".to_owned()))]);
    assert!(desk.composing);
    desk.frame(vec![press(Key::Enter, NONE)]);
    assert_eq!(desk.cell(3, PLACE), "태백");
    desk.frame(vec![]);
    // Also in the next cell, without a pause.
    assert!(desk.composing);
    compose(&mut desk, &["ㅎ", "하", "한"], "한");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(7, PLACE), "한");
}

#[test]
fn a_letter_that_is_composed_is_neither_lost_nor_doubled() {
    for sent_again in [false, true] {
        let ways: [Way; 6] = [
            ("another cell", |d| d.click(d.at("value 1 7"))),
            ("a fact", |d| d.click(d.at("fact note"))),
            ("the search", |d| d.click(d.at("search"))),
            ("the landmarks", |d| d.click(d.written("랜드마크"))),
            ("another set", |d| d.click(d.at(&format!("set {SCANS}")))),
            ("the bar", |d| d.click(d.written(WRITING))),
        ];
        for (way, go) in ways {
            let mut desk = table();
            desk.click(desk.at("value 1 3"));
            compose(&mut desk, &["ㄱ", "가"], "가");
            desk.frame(vec![step("ㅇ")]);
            desk.frame(vec![step("으")]);
            desk.frame(vec![step("은")]);
            desk.frames(1);
            go(&mut desk);
            if sent_again {
                desk.frame(late("은"));
            }
            desk.frames(3);
            let photos = &desk.app.state.sets[PHOTOS];
            assert_eq!(photos.text(3, PLACE), "가은", "{way}");
            // Nothing of it has come into the next field.
            let place = |e: usize| photos.text(e, PLACE) == "은";
            assert!(!(0..60).any(place), "{way}");
            assert!(!desk.writing() || way == "a fact", "{way}");
            assert!(!desk.texts().any(|t| t == "은"), "{way}");
        }
    }
}

#[test]
fn a_letter_is_composed_on_when_the_window_changes_its_size() {
    let mut desk = table();
    desk.click(desk.at("value 1 3"));
    desk.frame(vec![step("ㄱ")]);
    desk.frame(vec![step("가")]);
    for size in [
        vec2(1100.0, 700.0),
        vec2(2000.0, 1200.0),
        vec2(1100.0, 300.0),
    ] {
        desk.size = size;
        for _ in 0..3 {
            desk.frames(1);
            assert!(desk.composing, "at {size:?}");
        }
        desk.frame(vec![step("각")]);
        assert!(desk.writing());
        assert_eq!(desk.hand(), Some((3, PLACE)));
    }
    desk.frame(late("각"));
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, PLACE), "각");
}

#[test]
fn enter_right_after_a_letter_puts_in_all_of_it() {
    // Both come within one frame if it takes long.
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.frame(vec![step("ㄱ")]);
    let mut events = late("가");
    events.push(press(Key::Enter, NONE));
    events.push(Event::Text("나".to_owned()));
    events.push(press(Key::Enter, NONE));
    desk.frame(events);
    desk.frames(5);
    assert_eq!(desk.cell(3, Field::Note), "가");
    assert_eq!(desk.cell(7, Field::Note), "나");
    assert_eq!(desk.hand(), Some((10, Field::Note)));

    // And so do a press on another cell and what is typed into it.
    let to = desk.at("note 0");
    let mut events = vec![Event::Text("다".to_owned()), Event::PointerMoved(to)];
    events.extend([button(to, true, NONE), button(to, false, NONE)]);
    events.push(Event::Text("라".to_owned()));
    desk.frame(events);
    desk.frames(3);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(10, Field::Note), "다");
    assert_eq!(desk.cell(0, Field::Note), "라");
}

#[test]
fn a_letter_that_is_composed_can_be_taken_away_again() {
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.frame(vec![step("ㄱ")]);
    desk.frame(vec![step("")]);
    desk.frames(1);
    assert!(desk.writing());
    desk.write("나");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Note), "나");
    // Escape in the middle of a letter leaves everything as it was.
    desk.click(desk.at("note 3"));
    desk.frame(vec![step("ㄷ")]);
    desk.key(Key::Escape, NONE);
    desk.frame(late("ㄷ"));
    desk.frames(1);
    assert!(!desk.writing());
    assert_eq!(desk.cell(3, Field::Note), "나");
}

/// The variables that have a column now.
fn columns(desk: &mut Desk) -> Vec<usize> {
    desk.look();
    let count = desk.app.state.set().variables.len();
    let shown = |v: &usize| desk.app.seen.contains_key(&format!("heading {v}"));
    (0..count).filter(shown).collect()
}

#[test]
fn whole_columns_are_turned_one_by_one() {
    let mut desk = wide_table();
    let first = columns(&mut desk);
    assert_eq!(first[0], 0);
    assert!((3..12).contains(&first.len()));
    desk.check_words();
    let arrow = desk.at("columns after");
    desk.click(arrow);
    assert_eq!(columns(&mut desk)[0], 1);
    // It stays where it is to be pressed again and again.
    assert_eq!(desk.at("columns after"), arrow);
    for _ in 0..12 {
        desk.click(arrow);
        assert!(desk.app.seen.contains_key("name 0") && desk.app.seen.contains_key("note 0"));
        desk.check_words();
    }
    let last = columns(&mut desk);
    assert_eq!(last.last(), Some(&11));
    assert!(last.len() >= 2);
    desk.click(desk.at("columns before"));
    assert_eq!(columns(&mut desk)[0], last[0] - 1);

    // With the wheel to the side.
    let wheel = |x: f32, modifiers| Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: if modifiers == SHIFT {
            vec2(0.0, x)
        } else {
            vec2(x, 0.0)
        },
        modifiers,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
    };
    desk.frame(vec![Event::PointerMoved(desk.at("name 1"))]);
    let top = desk.rows();
    desk.frame(vec![wheel(1.0, NONE); 3]);
    assert_eq!(columns(&mut desk)[0], last[0] - 4);
    desk.frame(vec![wheel(-1.0, NONE)]);
    assert_eq!(columns(&mut desk)[0], last[0] - 3);
    desk.frame(vec![wheel(1.0, SHIFT)]);
    assert_eq!(columns(&mut desk)[0], last[0] - 4);
    desk.frames(20);
    assert_eq!(desk.rows(), top);

    // Everything is there if there is room for it.
    desk.size = vec2(2560.0, 1440.0);
    assert_eq!(columns(&mut desk).len(), 12);
    assert!(!desk.app.seen.contains_key("columns after"));
}

#[test]
fn the_hand_takes_the_columns_along() {
    let mut desk = wide_table();
    desk.click(desk.at("name 3"));
    for v in 0..12 {
        desk.key(Key::ArrowRight, NONE);
        assert_eq!(desk.hand(), Some((3, Field::Value(v))));
        let shown = columns(&mut desk);
        assert!(shown.contains(&v), "{v} is not in {shown:?}");
        assert!(desk.app.seen.contains_key("hand"));
    }
    desk.key(Key::ArrowRight, NONE);
    desk.key(Key::Tab, NONE);
    desk.key(Key::ArrowRight, NONE);
    assert_eq!(columns(&mut desk)[0], 0);
    // It can be left behind, and comes into view again when something is typed.
    for _ in 0..12 {
        desk.click(desk.at("columns after"));
    }
    assert!(!columns(&mut desk).contains(&0));
    assert_eq!(desk.hand(), Some((7, GENUS)));
    assert!(desk.composing);
    compose(&mut desk, &["ㄱ", "가"], "가");
    assert_eq!(columns(&mut desk)[0], 0);
    assert!(desk.says("가") && desk.writing());
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(7, GENUS), "가");
}

#[test]
fn a_cell_that_is_changed_comes_into_view() {
    let ways: [Way; 5] = [
        ("delete", |desk| desk.key(Key::Delete, NONE)),
        ("backspace", |desk| desk.key(Key::Backspace, NONE)),
        ("cut", |desk| desk.frame(vec![Event::Cut])),
        ("paste", |desk| {
            desk.frame(vec![Event::Paste("neu".to_owned())]);
        }),
        // It cannot be done, and the reason is about this cell.
        ("a name", |desk| {
            desk.key(Key::ArrowLeft, CTRL);
            away(desk);
            desk.key(Key::Delete, NONE);
        }),
    ];
    for (way, act) in ways {
        let mut desk = wide_table();
        desk.click(desk.at("value 1 3"));
        away(&mut desk);
        act(&mut desk);
        assert!(desk.shown("hand"), "{way}");
        let place = desk.app.seen["hand"];
        assert!(
            place.top() > 210.0 && place.bottom() < desk.size.y - 40.0,
            "{way}: {place:?}"
        );
    }
    // Also if it is being written in for some time.
    let mut desk = wide_table();
    desk.click(desk.at("value 1 3"));
    desk.write("abc");
    down(&mut desk);
    assert!(!desk.shown("hand"));
    desk.write("d");
    assert!(desk.shown("hand") && desk.says("abcd"));
    // And with the arrows through what is suggested.
    desk.key(Key::Escape, NONE);
    desk.key(Key::F2, NONE);
    down(&mut desk);
    desk.key(Key::ArrowDown, NONE);
    assert!(desk.writing() && desk.shown("hand") && desk.shown("suggestion 0"));
    // To copy it is no change.
    desk.key(Key::Escape, NONE);
    away(&mut desk);
    desk.frame(vec![Event::Copy]);
    assert!(!desk.shown("hand"));

    // The table does not go back to the first of many cells if others of them are seen.
    let mut desk = table();
    desk.click(desk.at("value 1 0"));
    desk.key(Key::ArrowDown, CTRL | SHIFT);
    let rows = desk.rows();
    assert!(!rows.contains(&0));
    desk.key(Key::Delete, NONE);
    assert_eq!((desk.cell(0, PLACE), desk.cell(59, PLACE)), ("", ""));
    assert_eq!(desk.rows(), rows);
}

/// Goes to other rows and columns than those of the cell in hand.
fn away(desk: &mut Desk) {
    for _ in 0..12 {
        desk.click(desk.at("columns after"));
    }
    down(desk);
    assert!(!desk.shown("hand"));
}

/// To the last rows, with the wheel.
fn down(desk: &mut Desk) {
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -60.0),
        modifiers: NONE,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
    };
    let middle = 0.5 * desk.size;
    desk.frame(vec![Event::PointerMoved(middle.to_pos2())]);
    desk.frame(vec![wheel]);
    desk.frames(30);
}

#[test]
fn a_range_reaches_over_columns_that_are_out_of_sight() {
    let mut desk = wide_table();
    desk.click(desk.at("name 3"));
    desk.key(Key::ArrowRight, CTRL | SHIFT);
    assert!(desk.says("칸 14개."));
    desk.frame(vec![Event::Copy]);
    let copied = desk.copied.clone().unwrap_or_default();
    assert_eq!(copied.split('\t').count(), 14);
}

#[test]
fn variables_are_added_named_moved_and_taken_away() {
    let mut desk = table();
    let names = |desk: &Desk| -> Vec<String> {
        let all = desk.app.state.set().variables.iter();
        all.map(|v| v.name.clone()).collect()
    };
    assert!(desk.says("변수 고치기"));
    desk.click(desk.at("variables"));
    desk.look();
    assert!(desk.app.seen.contains_key("name of variable 0") && desk.says("새 변수 이름"));

    desk.click(desk.at("new variable"));
    compose(&mut desk, &["ㅊ", "츠", "층"], "층");
    desk.click(desk.at("add variable"));
    assert_eq!(names(&desk), ["속", "산지", "층"]);
    // The next one can be typed at once.
    desk.write("채집자");
    desk.key(Key::Enter, NONE);
    assert_eq!(names(&desk), ["속", "산지", "층", "채집자"]);
    for (name, why) in [
        ("", "변수에는 이름이 있어야 합니다."),
        ("산지", "같은 이름의 변수가 이미 있습니다."),
    ] {
        if !name.is_empty() {
            desk.write(name);
        }
        desk.key(Key::Enter, NONE);
        desk.frames(1);
        assert!(desk.says(why), "{why}");
        assert_eq!(names(&desk).len(), 4);
    }
    desk.key(Key::A, CTRL);
    desk.key(Key::Backspace, NONE);
    desk.frames(1);
    assert!(!desk.says("이미 있습니다"));

    // A name is put right where it stands.
    desk.click(desk.at("name of variable 2"));
    desk.key(Key::A, CTRL);
    desk.write("산지");
    desk.key(Key::Enter, NONE);
    desk.frames(2);
    assert!(desk.says("같은 이름의 변수가 이미 있습니다."));
    assert_eq!(names(&desk)[2], "층");
    desk.key(Key::A, CTRL);
    desk.write("층서");
    desk.key(Key::Enter, NONE);
    assert_eq!(names(&desk)[2], "층서");

    desk.click(desk.at("아래로 0"));
    assert_eq!(names(&desk), ["산지", "속", "층서", "채집자"]);
    // Whoever remembers a variable goes with it.
    assert_eq!(desk.app.sorting(), Some(1));
    desk.click(desk.at("위로 1"));
    assert_eq!(names(&desk)[..2], ["속", "산지"]);
    // The first cannot go up, nor the last one down.
    desk.click(desk.at("위로 0"));
    desk.click(desk.at("아래로 3"));
    assert_eq!(names(&desk), ["속", "산지", "층서", "채집자"]);

    desk.click(desk.at("지우기 1"));
    desk.look();
    assert_eq!(names(&desk), ["속", "층서", "채집자"]);
    assert!(desk.says("산지 변수와 값 60개를 지웠습니다."));
    desk.click(desk.at("variable back"));
    assert_eq!(names(&desk), ["속", "산지", "층서", "채집자"]);
    assert_eq!(desk.cell(3, PLACE), "문경 가은");
    desk.look();
    assert!(!desk.says("지웠습니다") && !desk.app.seen.contains_key("variable back"));
    // A press elsewhere closes it, and does what it does there.
    desk.click(desk.at("name 10"));
    assert!(!desk.shown("new variable"));
    assert_eq!(desk.hand(), Some((10, Field::Name)));
}

#[test]
fn the_bar_of_a_long_list_of_variables_lies_beside_its_buttons() {
    let mut desk = table();
    desk.click(desk.at("variables"));
    let short = desk.app.seen["지우기 0"];
    let field = desk.app.seen["name of variable 0"];
    desk.key(Key::Escape, NONE);
    for i in 3..=40 {
        change(&mut desk, Change::Add(format!("변수 {i}")));
    }
    desk.click(desk.at("variables"));
    let long = desk.app.seen["지우기 0"];
    assert_eq!(long.size(), short.size());
    assert!(long.right() < short.right() - 8.0, "{long:?} {short:?}");
    // The name makes room for it.
    assert_eq!(desk.app.seen["name of variable 0"].left(), field.left());
    // Its last points as well.
    desk.click(long.right_center() - vec2(1.0, 0.0));
    assert_eq!(desk.app.state.set().variables.len(), 39);
    desk.click(desk.app.seen["지우기 1"].right_center() - vec2(1.0, 0.0));
    let names = desk.app.state.set().variables.iter().map(|v| &*v.name);
    assert_eq!(names.take(2).collect::<Vec<_>>(), ["산지", "변수 4"]);
}

#[test]
fn the_list_of_the_variables_has_the_keyboard_while_it_is_open() {
    for empty in [false, true] {
        let mut desk = table();
        if empty {
            change(&mut desk, Change::Remove(1));
            change(&mut desk, Change::Remove(0));
            desk.frames(2);
        }
        let chosen = desk.app.state.selected();
        desk.click(desk.at("variables"));
        // A new name can be written at once.
        desk.write("채집자");
        desk.key(Key::ArrowDown, NONE);
        desk.key(Key::Enter, NONE);
        let names = |desk: &Desk| -> Vec<String> {
            let all = desk.app.state.set().variables.iter();
            all.map(|v| v.name.clone()).collect()
        };
        assert_eq!(names(&desk).last().map(String::as_str), Some("채집자"));
        // Also if none of its fields has the keyboard, the table does not get it.
        desk.write("x");
        desk.key(Key::Enter, NONE);
        let last = names(&desk).len() - 1;
        desk.click(desk.at(&format!("위로 {last}")));
        assert_eq!(names(&desk)[last - 1], "x");
        for key in [Key::ArrowDown, Key::ArrowRight, Key::Enter] {
            desk.key(key, NONE);
        }
        assert_eq!(desk.app.state.selected(), chosen);
        assert_eq!(desk.app.state.screen, Screen::Library);
        assert!(desk.shown("new variable"));
        desk.key(Key::Escape, NONE);
        assert!(!desk.shown("new variable"));
        desk.key(Key::ArrowDown, NONE);
        assert_eq!(desk.hand(), Some((chosen, Field::Name)));
    }
    // As long as nothing is written it goes with the first Escape.
    let mut desk = table();
    desk.click(desk.at("variables"));
    desk.key(Key::Escape, NONE);
    assert!(!desk.shown("new variable"));
    desk.click(desk.at("variables"));
    desk.write("x");
    desk.key(Key::Escape, NONE);
    assert!(desk.shown("new variable"));
    // Only what was written is gone, and one can go on.
    desk.write("채집자");
    desk.key(Key::Enter, NONE);
    let last = desk.app.state.set().variables.last();
    assert_eq!(last.map(|v| v.name.as_str()), Some("채집자"));
    desk.key(Key::Escape, NONE);
    assert!(!desk.shown("new variable"));
}

#[test]
fn a_variable_that_comes_back_sorts_the_specimens_as_before() {
    let mut desk = table();
    // Another one that makes groups, and a specimen far down.
    change(&mut desk, Change::Add("sex".to_owned()));
    let (some, others): (Vec<usize>, Vec<usize>) = (0..60).partition(|i| i % 3 == 0);
    let sex = Field::Value(2);
    change(&mut desk, Change::fill("F", &some, &[sex]));
    change(&mut desk, Change::fill("M", &others, &[sex]));
    let sorting = |desk: &Desk| {
        let by = desk.app.sorting().expect("one of them");
        desk.app.state.set().variables[by].name.clone()
    };
    desk.frames(1);
    desk.app.state.choose(44);
    desk.frames(2);
    assert_eq!(sorting(&desk), "속");
    desk.click(desk.at("variables"));
    for _ in 0..2 {
        desk.click(desk.at("지우기 0"));
        assert_eq!(sorting(&desk), "산지");
        assert!(desk.rows().contains(&44));
        desk.click(desk.at("variable back"));
        assert_eq!(sorting(&desk), "속");
        assert!(desk.rows().contains(&44));
    }
    // With the keys, forth and back again.
    desk.key(Key::Escape, NONE);
    for _ in 0..2 {
        desk.key(Key::Y, CTRL);
        assert_eq!(sorting(&desk), "산지");
        desk.key(Key::Z, CTRL);
        assert_eq!(sorting(&desk), "속");
    }
    // What the user has chosen since then stays.
    desk.key(Key::Y, CTRL);
    let choice = desk.app.seen["grouping"];
    desk.click(choice.center());
    assert_eq!(sorting(&desk), "sex");
    desk.key(Key::Z, CTRL);
    assert_eq!(sorting(&desk), "sex");
    // It goes when its adding is taken back, and comes back when that is done again.
    for _ in 0..3 {
        desk.key(Key::Z, CTRL);
    }
    assert_eq!(sorting(&desk), "속");
    for _ in 0..3 {
        desk.key(Key::Y, CTRL);
    }
    assert_eq!(sorting(&desk), "sex");
}

#[test]
fn the_shapes_have_the_colours_of_a_variable_again_that_comes_back() {
    let mut desk = Desk::new(Screen::Space);
    desk.click(desk.at("group 1"));
    let points = |desk: &mut Desk| {
        desk.look();
        let all = desk.app.seen.keys().filter(|n| n.starts_with("point "));
        all.count()
    };
    let before = points(&mut desk);
    assert!(before < 57);
    change(&mut desk, Change::Remove(0));
    assert_eq!(points(&mut desk), 57);
    desk.app.take_back(false);
    desk.app.state.screen = Screen::Space;
    assert_eq!(points(&mut desk), before);
}

#[test]
fn the_sentence_about_what_was_taken_away_goes_with_the_next_change() {
    let mut desk = table();
    desk.click(desk.at("variables"));
    desk.look();
    desk.click(desk.at("지우기 0"));
    desk.look();
    assert!(desk.says("속 변수와 값 60개를 지웠습니다."));
    // Another variable sorts them.
    assert_eq!(desk.app.sorting(), Some(0));
    desk.click(desk.at("new variable"));
    desk.write("새것");
    desk.key(Key::Enter, NONE);
    desk.look();
    assert!(!desk.says("지웠습니다"));
}

#[test]
fn a_press_on_a_heading_leads_to_the_name_of_the_variable() {
    let mut desk = table();
    desk.click(desk.at("heading 1"));
    desk.look();
    assert!(desk.app.seen.contains_key("name of variable 1"));
    desk.key(Key::A, CTRL);
    compose(&mut desk, &["ㄱ", "고", "곳"], "곳");
    // Closed with it still in the field, which is as good as Enter.
    desk.click(desk.at("name 19"));
    assert_eq!(desk.app.state.set().variables[1].name, "곳");
    desk.look();
    assert!(!desk.app.seen.contains_key("new variable"));
    // Escape gives up the name first and closes the list then.
    desk.click(desk.at("heading 1"));
    desk.write("x");
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.app.state.set().variables[1].name, "곳");
    assert!(desk.shown("new variable"));
    desk.key(Key::Escape, NONE);
    assert!(!desk.shown("new variable"));
    // However short the press is, also if the list is open already: what is typed goes in then.
    let mut desk = table();
    for typed in ["", "채집자"] {
        desk.write(typed);
        for heading in ["heading 0", "heading 1"] {
            let at = desk.at(heading);
            tap(&mut desk, at);
            assert!(desk.shown("new variable"), "{typed} {heading}");
        }
        desk.click(desk.at("new variable"));
    }
    assert_eq!(names(&desk), ["속", "산지", "채집자"]);
}

#[test]
fn the_column_of_a_new_variable_is_in_view() {
    let mut desk = wide_table();
    assert!(!columns(&mut desk).contains(&11));
    desk.click(desk.at("variables"));
    desk.look();
    desk.click(desk.at("new variable"));
    desk.write("열둘");
    desk.key(Key::Enter, NONE);
    assert!(columns(&mut desk).contains(&12));
    desk.key(Key::Escape, NONE);
    desk.key(Key::Escape, NONE);
    assert!(!desk.shown("new variable"));
    // It goes in the same way as every other.
    desk.click(desk.at("value 12 3"));
    desk.write("첫 값");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Value(12)), "첫 값");
}

#[test]
fn a_set_without_variables_gets_its_first_one() {
    let mut desk = table();
    change(&mut desk, Change::Remove(1));
    change(&mut desk, Change::Remove(0));
    desk.frames(2);
    desk.check_words();
    assert!(desk.says("변수 더하기"));
    assert_eq!(desk.app.sorting(), None);
    desk.click(desk.at("variables"));
    desk.look();
    desk.click(desk.at("new variable"));
    desk.write("속");
    desk.key(Key::Enter, NONE);
    desk.click(desk.at("value 0 3"));
    desk.write("Olenellus");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, GENUS), "Olenellus");
    assert!(desk.app.state.set().variables[0].taxon);
}

#[test]
fn a_list_of_many_variables_stays_in_the_window() {
    let mut desk = wide_table();
    for size in [vec2(1440.0, 900.0), vec2(1100.0, 700.0)] {
        desk.size = size;
        desk.frames(2);
        desk.click(desk.at("variables"));
        desk.look();
        let window = Rect::from_min_size(Pos2::ZERO, size);
        assert!(window.contains_rect(desk.app.seen["add variable"]));
        // The name that is asked for is in view.
        desk.click(desk.at("variables"));
        assert!(!desk.shown("add variable"));
        for _ in 0..12 {
            desk.click(desk.at("columns after"));
        }
        desk.click(desk.at("heading 11"));
        desk.frames(12);
        let name = desk.app.seen["name of variable 11"];
        assert!(name.bottom() < desk.app.seen["new variable"].top() + 4.0);
        desk.key(Key::Escape, NONE);
        desk.key(Key::Escape, NONE);
        assert!(!desk.shown("add variable"));
    }
}

#[test]
fn the_facts_begin_with_all_variables_also_those_without_a_value() {
    let mut desk = Desk::new(Screen::Library);
    change(&mut desk, Change::Add("채집자".to_owned()));
    desk.click(desk.at("cell 3"));
    desk.look();
    desk.check_words();
    let y = |name: &str| desk.app.seen[name].center().y;
    assert!(y("fact 0") < y("fact 1") && y("fact 1") < y("fact 2"));
    assert!(y("fact 2") < y("fact note"));
    assert!(desk.says("채집자"));
    // The group is among them and not beside the name, but on the other screen it is.
    let genus = |desk: &Desk| desk.texts().filter(|t| *t == "Estaingia").count();
    let heads = 1;
    assert_eq!(genus(&desk), heads + 1);
    desk.app.state.screen = Screen::Landmarks;
    desk.frames(2);
    assert!(genus(&desk) >= 1);
}

#[test]
fn a_fact_is_changed_where_it_stands() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("cell 3"));
    desk.click(desk.at("fact 1"));
    assert_eq!(desk.hand(), Some((3, PLACE)));
    assert!(desk.writing());
    assert_eq!(desk.offered(), ["영월 마차리 22", "태백 직운산 17"]);
    compose(&mut desk, &["ㅌ", "태"], "태");
    assert_eq!(desk.offered(), ["태백 직운산 17"]);
    desk.key(Key::ArrowDown, NONE);
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, PLACE), "태백 직운산");
    // On to the note.
    assert_eq!(desk.hand(), Some((3, Field::Note)));
    desk.write("조각");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.cell(3, Field::Note), "조각");
    assert_eq!(desk.hand(), None);
    // On the sheet the words under the picture are new at once.
    desk.frames(1);
    assert!(desk.texts().filter(|t| *t == "태백 직운산").count() > 5);

    desk.click(desk.at("fact note"));
    desk.write("weg");
    desk.key(Key::Escape, NONE);
    assert!(!desk.writing());
    desk.key(Key::Escape, NONE);
    assert_eq!((desk.hand(), desk.cell(3, Field::Note)), (None, "조각"));
    // Another specimen is pressed while something is written.
    desk.click(desk.at("fact note"));
    desk.write("halb");
    desk.click(desk.at("cell 7"));
    assert_eq!(desk.cell(3, Field::Note), "halb");
    assert_eq!(desk.app.state.selected(), 7);
    // And back. The fact is of the specimen where it was.
    desk.key(Key::Z, CTRL);
    assert_eq!(desk.app.state.selected(), 3);
    assert_eq!(desk.cell(3, Field::Note), "조각");
}

#[test]
fn variables_without_room_among_the_facts_are_counted() {
    let mut desk = wide_table();
    desk.size = vec2(1100.0, 700.0);
    desk.app.library.table = false;
    desk.look();
    desk.check_words();
    let shown = |desk: &Desk| {
        let all = 0..12;
        all.filter(|v| desk.app.seen.contains_key(&format!("fact {v}")))
            .count()
    };
    let few = shown(&desk);
    assert!((1..12).contains(&few), "{few}");
    assert!(desk.says(&format!("변수 {}개는 표에 있습니다", 12 - few)));
    assert!(desk.app.seen.contains_key("fact note") && desk.app.seen.contains_key("edit"));
    // The other facts are not pushed out by them.
    assert!(desk.says("중심 크기") && desk.says("평균과의 거리"));
    // The change of one of them is shown when it is taken back.
    let all: Vec<usize> = (0..60).collect();
    change(
        &mut desk,
        Change::fill("neu", &all[4..5], &[Field::Value(11)]),
    );
    desk.key(Key::Z, CTRL);
    assert!(desk.shown("fact 11"));
    assert_eq!(desk.app.state.selected(), 4);
}

#[test]
fn the_group_is_always_among_the_facts_and_the_rest_leads_to_the_table() {
    for table in [false, true] {
        let mut desk = wide_table();
        // The one that sorts them is the last now.
        change(
            &mut desk,
            Change::Move {
                variable: 0,
                to: 11,
            },
        );
        assert_eq!(desk.app.sorting(), Some(11));
        for size in [
            vec2(1100.0, 640.0),
            vec2(1100.0, 700.0),
            vec2(1440.0, 900.0),
        ] {
            desk.app.library.table = table;
            desk.size = size;
            desk.key(Key::Escape, NONE);
            desk.app.state.choose(5);
            desk.look();
            desk.check_words();
            let shown = |desk: &Desk, v: usize| desk.app.seen.contains_key(&format!("fact {v}"));
            assert!(shown(&desk, 11), "at {size:?}");
            assert!(desk.app.seen["edit"].bottom() < size.y - 16.0);
            let first = (0..12).find(|v| !shown(&desk, *v)).expect("not all fit");
            let rest = desk.at("facts in the table");
            if table {
                tap(&mut desk, rest);
            } else {
                desk.click(rest);
            }
            assert!(desk.app.library.table);
            assert_eq!(desk.hand(), Some((5, Field::Value(first))));
            assert!(desk.shown("hand") && !desk.writing());
        }
        // Also if the search does not find the specimen.
        desk.key(Key::Escape, NONE);
        desk.click(desk.at("search"));
        let last = desk.cell(59, Field::Name).to_owned();
        desk.write(&last);
        assert_eq!(desk.rows(), [59]);
        desk.click(desk.at("facts in the table"));
        assert!(desk.shown("hand") && desk.rows().contains(&5));
    }
    // One without a landmark, about which more is said.
    let mut desk = Desk::new(Screen::Library);
    desk.size = vec2(1100.0, 700.0);
    for v in 0..2 {
        change(&mut desk, Change::Add(format!("변수 {v}")));
    }
    let mut entries = desk.app.state.set().entries.iter();
    let short = entries.position(|e| e.placed() < e.landmarks.len());
    desk.app.state.choose(short.expect("one of them"));
    desk.look();
    desk.check_words();
    assert!(desk.app.seen.contains_key("fact 0"));
}

#[test]
fn both_screens_take_back_what_was_done_on_them() {
    let mut desk = table();
    desk.click(desk.at("note 3"));
    desk.write("x");
    desk.key(Key::Enter, NONE);
    desk.app.state.choose(0);
    desk.app.state.remove_mark(4);
    desk.click(desk.at("undo"));
    let note = |desk: &Desk| desk.app.state.sets[PHOTOS].entries[3].note.clone();
    let placed = |desk: &Desk| desk.app.state.sets[PHOTOS].entries[0].placed();
    assert_eq!((note(&desk).as_str(), placed(&desk)), ("", 17));
    desk.click(desk.at("redo"));
    assert_eq!((note(&desk).as_str(), placed(&desk)), ("x", 17));
    desk.app.state.screen = Screen::Landmarks;
    desk.frames(1);
    desk.key(Key::Z, CTRL);
    assert_eq!((note(&desk).as_str(), placed(&desk)), ("x", 18));
    desk.key(Key::Y, CTRL);
    assert_eq!((note(&desk).as_str(), placed(&desk)), ("x", 17));
}

#[test]
fn taking_back_leads_to_the_set_and_the_cell_where_it_was() {
    let mut desk = table();
    desk.click(desk.at("note 0"));
    desk.key(Key::ArrowDown, CTRL);
    let (last, _) = desk.hand().expect("a cell in hand");
    desk.write("ganz unten");
    desk.key(Key::Tab, NONE);
    desk.click(desk.at(&format!("set {SCANS}")));
    assert_eq!(desk.app.state.set, SCANS);
    desk.click(desk.at("undo"));
    assert_eq!(desk.app.state.set, PHOTOS);
    assert_eq!(desk.hand(), Some((last, Field::Note)));
    let place = desk.app.seen["hand"];
    assert!(place.top() > 210.0 && place.bottom() < desk.size.y - 40.0);
    // On the sheet it is among the facts, also if that set was a table before.
    desk.click(desk.at(&format!("set {SCANS}")));
    desk.click(desk.written("도판"));
    desk.click(desk.at("redo"));
    assert!(desk.app.state.set == PHOTOS && !desk.app.library.table);
    assert_eq!((desk.hand(), desk.app.state.selected()), (None, last));
    assert!(desk.says("ganz unten"));

    // Also a column that is out of sight.
    let mut desk = wide_table();
    desk.click(desk.at("columns after"));
    desk.key(Key::Z, CTRL);
    assert!(columns(&mut desk).contains(&11));
}

#[test]
fn all_that_know_a_variable_go_with_it() {
    let mut desk = Desk::new(Screen::Space);
    desk.click(desk.at("group 1"));
    let points = |desk: &mut Desk| {
        desk.look();
        let all = desk.app.seen.keys().filter(|n| n.starts_with("point "));
        all.count()
    };
    let before = points(&mut desk);
    assert!(before < 57);
    change(&mut desk, Change::Move { variable: 0, to: 1 });
    assert_eq!(points(&mut desk), before);
    change(&mut desk, Change::Add("새것".to_owned()));
    change(&mut desk, Change::Move { variable: 2, to: 0 });
    assert_eq!(points(&mut desk), before);
    // Its name is another one now. Still the same group is hidden.
    let photos = desk.app.state.set();
    let hidden = photos.legend(Some(2))[1].members.clone();
    change(
        &mut desk,
        Change::fill("Novus", &hidden, &[Field::Value(2)]),
    );
    assert_eq!(points(&mut desk), 57);
    desk.app.take_back(false);
    desk.app.state.screen = Screen::Space;
    assert_eq!(points(&mut desk), before);
    // Without it another variable gives the colours.
    change(&mut desk, Change::Remove(2));
    assert_eq!(points(&mut desk), 57);
    desk.check_words();
}

#[test]
fn an_opened_library_takes_the_changes_of_the_former_one_along() {
    let folder = Folder::new("ledger");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    let own = desk.app.state.imported();
    // One in a set that goes and one in a set that stays.
    desk.app.state.choose_set(own + PHOTOS);
    desk.frames(1);
    change(&mut desk, Change::fill("bleibt", &[0], &[Field::Note]));
    desk.app.state.choose_set(0);
    desk.frames(1);
    change(&mut desk, Change::fill("geht", &[0], &[Field::Note]));
    let second = folder.options(&modan2_library());
    desk.app.import = crate::opening::Import::new(&desk.ctx, second.shelf, second.database);
    desk.wait_for_library();
    assert!(desk.app.state.can_take_back(false));
    desk.click(desk.at("undo"));
    assert_eq!(desk.app.state.set, own + PHOTOS);
    assert_eq!(desk.cell(0, Field::Note), "");
    assert!(!desk.app.state.can_take_back(false));
}

#[test]
fn the_table_has_room_for_its_words_in_every_window() {
    for wide in [false, true] {
        for size in [
            vec2(1100.0, 700.0),
            vec2(1440.0, 900.0),
            vec2(2560.0, 1440.0),
        ] {
            let mut desk = if wide { wide_table() } else { table() };
            desk.size = size;
            desk.frames(3);
            desk.check_words();
            for name in ["name 0", "note 0"] {
                desk.click(desk.at(name));
                desk.check_words();
            }
            desk.key(Key::ArrowDown, SHIFT);
            desk.check_words();
        }
    }
}
