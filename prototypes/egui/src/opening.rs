//! Opening a Modan2 library, or a copy that was put aside: the file dialog, the import beside the
//! window, and the part of the left panel that shows both.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::{
    Align, Context, Event, ImeEvent, Popup, Rect, Response, ScrollArea, Sense, Stroke, Ui, pos2,
    vec2,
};
use modan3_study::{Kept, Opening, Outcome, Progress, Report, Set, Shelf, explanation};

use crate::theme::{self, BODY, regular, strong};
use crate::widgets::{self, Kind, text};
use crate::{App, PAD, note, note_height, start};

/// What was opened last and what came of it.
#[derive(Default)]
pub struct Import {
    /// Where the copy lives. `None` if nothing may be kept, as in a test.
    shelf: Option<Shelf>,
    running: Option<Running>,
    dialog: Option<Receiver<Answer>>,
    /// The button was pressed. The dialog needs the window, which only the frame knows.
    asked: bool,
    /// The last copy was opened or replaced, or there is none.
    settled: bool,
    report: Option<Report>,
    /// What there is to say instead of a report when the program starts.
    newer: Option<&'static str>,
    problem: Option<String>,
    /// Whether the list of the copies that were put aside was open in the last frame.
    listing: bool,
}

struct Running {
    opening: Opening,
    /// Whether a library is being copied, and not only a copy opened again.
    import: bool,
    /// Whether the user has asked for it just now, and not only started the program.
    wanted: bool,
    stopping: bool,
    /// How much of the bar is filled.
    share: f32,
    /// When the user did something last since it began.
    busy: Option<f64>,
}

/// So many seconds the user has to do nothing before other sets take the place of those he works
/// with. Whoever types from a paper stops for a moment after each value.
const QUIET: f64 = 2.0;

/// Whether this is something that the user does with what is on the screen. Letting go of a key is
/// the end of what may have opened the library.
pub fn is_work(event: &Event) -> bool {
    match event {
        Event::PointerButton { .. }
        | Event::Text(_)
        | Event::Copy
        | Event::Cut
        | Event::Paste(_) => true,
        // An empty one can come from the system by itself.
        Event::Ime(ImeEvent::Commit(text) | ImeEvent::Preedit { text, .. }) => !text.is_empty(),
        Event::Key { pressed, .. } => *pressed,
        _ => false,
    }
}

enum Answer {
    Chosen(PathBuf),
    Closed,
    /// This computer cannot show a file dialog.
    Impossible,
}

/// The sets to show, and whether the user has asked for them just now.
pub type Arrived = (Vec<Set>, bool);

impl Import {
    /// Opens the last copy, or imports a library that was given at the start.
    /// `shelf` is where the copies are, `database` a library to be imported at once.
    pub fn new(ctx: &Context, shelf: Option<Shelf>, database: Option<PathBuf>) -> Self {
        let mut import = Self {
            shelf,
            ..Self::default()
        };
        import.open(ctx, database);
        import
    }

    fn open(&mut self, ctx: &Context, database: Option<PathBuf>) {
        let Some(shelf) = self.shelf.clone() else {
            if database.is_some() {
                self.problem = Some("복사본을 둘 폴더를 찾지 못했습니다.".to_owned());
            }
            return;
        };
        let import = database.is_some();
        self.settled |= !import;
        let ctx = ctx.clone();
        let opening = Opening::start(shelf, database, move || ctx.request_repaint());
        self.follow(opening, import, import);
    }

    /// Whether what is being opened only has to be taken over.
    #[cfg(test)]
    pub fn outcome_is_there(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.opening.ended())
    }

    /// As if the user had chosen this file.
    #[cfg(test)]
    pub fn import(&mut self, ctx: &Context, database: PathBuf) {
        self.open(ctx, Some(database));
    }

    /// Opens one of the copies that were put aside.
    fn again(&mut self, ctx: &Context, number: u32) {
        if let Some(shelf) = self.shelf.clone() {
            let ctx = ctx.clone();
            let opening = Opening::again(shelf, number, move || ctx.request_repaint());
            self.follow(opening, false, true);
        }
    }

    fn follow(&mut self, opening: Opening, import: bool, wanted: bool) {
        self.report = None;
        self.newer = None;
        self.problem = None;
        self.running = Some(Running {
            opening,
            import,
            wanted,
            stopping: false,
            share: 0.0,
            busy: None,
        });
    }

    /// The user does something in this frame.
    pub fn disturb(&mut self, now: f64) {
        if let Some(running) = &mut self.running {
            running.busy = Some(now);
        }
    }

    /// How many seconds the sets that have come wait before they take the place of others. `None`
    /// if there are no such sets.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let running = self.running.as_ref()?;
        let left = |busy: f64| (busy + QUIET - now).max(0.0);
        (running.opening.brings_sets() == Some(true)).then(|| running.busy.map_or(0.0, left))
    }

    pub fn shelf(&self) -> Option<&Shelf> {
        self.shelf.as_ref()
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Looks what was chosen in the file dialog. Call once per frame.
    pub fn follow_dialog(&mut self, ctx: &Context) {
        let answer = self.dialog.as_ref().map(Receiver::try_recv);
        match answer {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.dialog = None;
                match answer {
                    Ok(Answer::Chosen(path)) => self.open(ctx, Some(path)),
                    Ok(Answer::Closed) => {}
                    Ok(Answer::Impossible) | Err(_) => {
                        let words = "이 컴퓨터에서는 파일 창을 열 수 없습니다. 프로그램을 \
                            실행할 때 Modan2.db 파일을 함께 넘기면 열립니다: modan3-egui \
                            경로/Modan2.db";
                        self.problem = Some(words.to_owned());
                    }
                }
            }
        }
    }

    /// Looks whether something has finished. Call once per frame, and before that put everything
    /// in that is being written if there are sets that take the place of others: whether those had
    /// changes is told from now on.
    pub fn collect(&mut self, ctx: &Context) -> Option<Arrived> {
        let running = self.running.as_ref()?;
        let outcome = running.opening.finished()?;
        let wanted = running.wanted;
        self.running = None;
        if !wanted {
            self.newer = self.shelf.as_ref().and_then(Shelf::newer);
        }
        match outcome {
            Outcome::Opened(sets, report) => {
                self.report = report;
                self.settled = true;
                return Some((sets, wanted));
            }
            Outcome::Failed(why) => self.problem = Some(why),
            Outcome::Empty | Outcome::Stopped => {}
        }
        if !self.settled {
            // Nothing came of the library given at the start, but there may be an older one.
            let problem = self.problem.take();
            self.open(ctx, None);
            self.problem = problem;
        }
        None
    }

    /// Shows the file dialog if the button was pressed. It belongs to the window, and macOS
    /// wants it from the window's own thread; another one waits for the answer.
    pub fn show_dialog(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if !std::mem::take(&mut self.asked) {
            return;
        }
        self.problem = None;
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title("Modan2 자료 열기")
            .add_filter("Modan2 자료", &["db"])
            .add_filter("모든 파일", &["*"])
            .set_parent(frame);
        let usual = std::env::home_dir().map(|h| h.join("PaleoBytes").join("Modan2"));
        if let Some(folder) = usual.filter(|f| f.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        start::forget_dialog_error();
        let chosen = dialog.pick_file();
        let (sender, answer) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let answer = match pollster::block_on(chosen) {
                Some(file) => Answer::Chosen(file.path().to_path_buf()),
                None if start::dialog_failed() => Answer::Impossible,
                None => Answer::Closed,
            };
            let _ = sender.send(answer);
            ctx.request_repaint();
        });
        self.dialog = Some(answer);
    }

    /// Stops what is being opened. Its end comes with one of the next frames.
    pub fn stop(&mut self) {
        if let Some(running) = &mut self.running {
            running.opening.stop();
            running.stopping = true;
        }
    }

    /// Whether nothing is being opened any more. What came of it does not count: the window is
    /// about to close.
    pub fn ended(&mut self) -> bool {
        self.running
            .take_if(|r| r.opening.finished().is_some())
            .is_some()
            || self.running.is_none()
    }

    /// The window closes: an import that has a moment to stop removes what it has copied. What
    /// is left otherwise goes at one of the next starts.
    pub fn close(&mut self) {
        self.stop();
        for _ in 0..100 {
            if self.ended() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn summary(&self) -> Vec<String> {
        let newer = self.newer.map(str::to_owned);
        let report = self.report.as_ref().map_or(Vec::new(), Report::sentences);
        report.into_iter().chain(newer).collect()
    }

    fn kept(&self) -> Vec<Kept> {
        self.shelf.as_ref().map_or(Vec::new(), Shelf::kept)
    }
}

/// Between a paragraph and the next.
const GAP: f32 = 8.0;

impl App {
    /// How high the part of the left panel is that opens libraries.
    pub fn opening_height(&self, ui: &Ui, width: f32) -> f32 {
        let height = |words: &str| note_height(ui, width, words);
        if let Some(running) = &self.import.running {
            // Opening the copy again cannot be stopped, and need not be.
            let button = if running.import { 12.0 + 32.0 } else { 0.0 };
            return PAD + 20.0 + 8.0 + 4.0 + button + PAD;
        }
        let summary: f32 = (self.import.summary().iter())
            .map(|w| height(w) + GAP)
            .sum();
        let warnings = self.import.report.as_ref().map_or(0, |r| r.warnings.len());
        let link = if warnings > 0 { 20.0 + GAP } else { 0.0 };
        let problem = self.import.problem();
        let problem = problem.map_or(0.0, |w| height(w) + GAP);
        let kept = if self.import.kept().is_empty() {
            0.0
        } else {
            20.0 + GAP
        };
        let explained = height(self.explained());
        PAD + summary + link + problem + widgets::CONTROL + GAP + kept + explained + PAD
    }

    /// What becomes of a change in the library that is open.
    fn explained(&self) -> &'static str {
        let first = self.state.sets.first();
        explanation(first.filter(|_| self.state.imported() > 0))
    }

    /// Below the tree: how to open a library, how far that is, and what came of it.
    pub fn opening(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let line = Stroke::new(1.0, t.line);
        ui.painter().hline(all.x_range(), all.top() + 0.5, line);
        let inner = all.shrink(PAD);
        let (left, width) = (inner.left(), inner.width());
        let mut y = inner.top();
        if let Some(running) = &mut self.import.running {
            let (words, share) = match running.opening.progress() {
                // At the end it reads the copy: the bar stays full.
                Progress::Reading => ("자료를 읽는 중".to_owned(), running.share),
                Progress::Copying(done, all) => (
                    format!("그림과 모델 복사 중 {done} / {all}"),
                    done as f32 / all.max(1) as f32,
                ),
            };
            running.share = share;
            let at = pos2(left, y + 10.0);
            text(ui.painter(), at, Align::Min, words, regular(BODY), t.text);
            y += 20.0 + 8.0;
            let bar = Rect::from_min_size(pos2(left, y), vec2(width, 4.0));
            widgets::progress(ui.painter(), bar, share, t);
            self.seen.insert("progress".to_owned(), bar);
            y += 4.0 + 12.0;
            if running.import {
                let rect = Rect::from_min_size(pos2(left, y), vec2(width, widgets::CONTROL));
                if running.stopping {
                    let words = "그만두는 중";
                    let font = regular(BODY);
                    text(
                        ui.painter(),
                        rect.center(),
                        Align::Center,
                        words,
                        font,
                        t.quiet,
                    );
                } else if widgets::button(ui, rect, "그만두기", Kind::Plain).clicked() {
                    running.opening.stop();
                    running.stopping = true;
                }
                self.seen.insert("stop".to_owned(), rect);
            }
            return;
        }

        for words in self.import.summary() {
            y += note(ui, pos2(left, y), width, &words, t.text) + GAP;
        }
        let warnings = self.import.report.as_ref().map(|r| &r.warnings);
        if let Some(warnings) = warnings.filter(|w| !w.is_empty()) {
            let words = format!("그대로 옮기지 못한 것 {}건", warnings.len());
            let r = widgets::link(ui, pos2(left, y + 10.0), &words);
            self.seen.insert("warnings".to_owned(), r.rect);
            Popup::menu(&r)
                .gap(8.0)
                .width(440.0)
                .close_behavior(eframe::egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    let scroll = ScrollArea::vertical().max_height(360.0);
                    scroll.show(ui, |ui| {
                        for words in warnings {
                            let height = note_height(ui, 440.0, words);
                            let size = vec2(440.0, height + 6.0);
                            let (rect, _) =
                                ui.allocate_exact_size(size, eframe::egui::Sense::hover());
                            note(ui, rect.min + vec2(0.0, 3.0), 440.0, words, t.text);
                        }
                    });
                });
            y += 20.0 + GAP;
        }
        if let Some(why) = self.import.problem() {
            let height = note(ui, pos2(left, y), width, why, t.alert);
            let rect = Rect::from_min_size(pos2(left, y), vec2(width, height));
            self.seen.insert("problem".to_owned(), rect);
            y += height + GAP;
        }
        let rect = Rect::from_min_size(pos2(left, y), vec2(width, widgets::CONTROL));
        if self.import.dialog.is_some() {
            let words = "파일 창이 열려 있습니다";
            text(
                ui.painter(),
                rect.center(),
                Align::Center,
                words,
                regular(BODY),
                t.quiet,
            );
        } else {
            self.import.asked |=
                widgets::button(ui, rect, "Modan2 자료 열기…", Kind::Plain).clicked();
            self.seen.insert("open".to_owned(), rect);
        }
        y += widgets::CONTROL + GAP;
        let kept = self.import.kept();
        if !kept.is_empty() {
            let r = widgets::link(ui, pos2(left, y + 10.0), &Kept::all(kept.len()));
            self.seen.insert("kept".to_owned(), r.rect);
            if let Some(number) = self.kept_list(&r, &kept) {
                self.import.again(ui.ctx(), number);
                ui.ctx().request_repaint();
            }
            y += 20.0 + GAP;
        }
        note(ui, pos2(left, y), width, self.explained(), t.quiet);
    }

    /// The copies that were put aside, in a list that opens at a link. Returns the number of the
    /// one that is to be opened.
    fn kept_list(&mut self, link: &Response, kept: &[Kept]) -> Option<u32> {
        const WIDTH: f32 = 400.0;
        // The next one that can be seen in part says that there are more.
        const MOST: f32 = 8.5 * KEPT;
        let mut chosen = None;
        let fresh = !self.import.listing;
        let long = kept.len() as f32 * KEPT > MOST;
        let width = widgets::row_width(&link.ctx, WIDTH, long);
        let list = Popup::menu(link)
            .gap(8.0)
            .width(WIDTH)
            .close_behavior(eframe::egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(WIDTH);
                let scroll = ScrollArea::vertical().auto_shrink([false, true]);
                scroll.max_height(MOST).show(ui, |ui| {
                    for (k, copy) in kept.iter().enumerate() {
                        let r = ui.push_id(copy.number, |ui| kept_row(ui, copy, width));
                        let r = r.inner;
                        if r.gained_focus() {
                            // With all of its row.
                            ui.scroll_to_rect(r.rect.expand2(vec2(0.0, 12.0)), None);
                        }
                        self.seen.insert(format!("open kept {k}"), r.rect);
                        if fresh && k == 0 {
                            r.request_focus();
                        }
                        if r.clicked() {
                            chosen = Some(copy.number);
                        }
                    }
                });
                if chosen.is_some() {
                    ui.close();
                }
            });
        self.import.listing = list.is_some();
        chosen
    }
}

/// How high a row of that list is.
const KEPT: f32 = 52.0;

/// What is in a copy that was put aside and when it was changed. Returns the button that opens it.
fn kept_row(ui: &mut Ui, kept: &Kept, width: f32) -> Response {
    let t = theme::of(ui.ctx());
    let (row, _) = ui.allocate_exact_size(vec2(width, KEPT), Sense::hover());
    let words = "열기";
    let size = vec2(widgets::button_width(ui, words), 28.0);
    let button = Rect::from_min_size(row.right_center() - vec2(size.x, 14.0), size);
    let p = ui.painter();
    let count = kept.size();
    let wide = |words: &str, font| widgets::width(p, words, font);
    let room = button.left() - 16.0 - row.left() - wide(&count, regular(BODY)) - 6.0;
    let at = row.min + vec2(0.0, 16.0);
    let (title, font) = (kept.title(), strong(BODY));
    let whole = wide(title, font.clone()) <= room;
    let r = widgets::text_within(p, at, Align::Min, room, title, font, t.text);
    let at = pos2(r.right() + 6.0, at.y);
    text(p, at, Align::Min, count, regular(BODY), t.text);
    let at = row.min + vec2(0.0, 36.0);
    text(p, at, Align::Min, kept.age(), regular(BODY), t.quiet);
    if !whole {
        let id = ui.scope_id().with("title");
        ui.interact(r, id, Sense::hover()).on_hover_text(title);
    }
    widgets::button(ui, button, words, Kind::Raised)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::state::Screen;
    use crate::tests::{Desk, Folder, modan2_library};

    /// What the panel offers belongs to what is going on.
    fn check_panel(desk: &Desk) {
        let seen = |name: &str| desk.app.seen.contains_key(name);
        let import = desk.app.import.running.as_ref().map(|r| r.import);
        assert_eq!(seen("progress"), import.is_some());
        assert_eq!(seen("stop"), import == Some(true));
        let dialog = desk.app.import.dialog.is_some();
        assert_eq!(seen("open"), import.is_none() && !dialog);
        assert!(import.is_some() || desk.says(desk.app.explained()));
        desk.check_words();
    }

    #[test]
    fn an_import_shows_how_far_it_is_and_what_came_of_it() {
        let folder = Folder::new("panel");
        let mut desk = Desk::with(Screen::Library, Options::default());
        desk.size = vec2(1100.0, 700.0);
        desk.frames(1);
        check_panel(&desk);
        let options = folder.options(&modan2_library());
        desk.app.import = Import::new(&Context::default(), options.shelf, options.database);
        while desk.app.import.running() {
            desk.frames(1);
            if desk.app.import.running() {
                check_panel(&desk);
            }
        }
        desk.frames(1);
        check_panel(&desk);
        assert!(desk.says("자료 2개, 표본 7개를 가져왔습니다."));
        let report = desk.app.import.report.as_mut().expect("it was imported");
        report.lost = 70;
        report.warnings = vec!["첫 번째".to_owned(), "두 번째".to_owned()];
        desk.frames(1);
        check_panel(&desk);
        // The folder is there, and more is not known.
        assert!(desk.says("파일 70개가 data 폴더에 없습니다."));
        if let Some(report) = &mut desk.app.import.report {
            report.folder = false;
        }
        desk.frames(1);
        check_panel(&desk);
        assert!(desk.says("파일 70개가 없습니다. Modan2.db 옆에 data 폴더가"));
        assert!(desk.says("그대로 옮기지 못한 것 2건"));
        desk.click(desk.at("warnings"));
        assert!(desk.says("첫 번째") && desk.says("두 번째"));
    }

    #[test]
    fn a_stopped_import_leaves_everything_as_it_was() {
        let folder = Folder::new("stop");
        let mut desk = Desk::with(Screen::Library, Options::default());
        let before = desk.app.state.sets.len();
        // Whether it is stopped in time or too late depends on who is faster.
        for _ in 0..10 {
            let options = folder.options(&modan2_library());
            desk.app.import = Import::new(&Context::default(), options.shelf, options.database);
            if let Some(running) = &mut desk.app.import.running {
                running.opening.stop();
                running.stopping = true;
            }
            desk.wait_for_library();
            check_panel(&desk);
            assert_eq!(desk.app.import.problem(), None);
            assert_eq!(desk.app.state.sets.len(), before);
            assert!(!desk.says("가져왔습니다"));
            let left = std::fs::read_dir(folder.file("shelf"));
            assert_eq!(left.map_or(0, Iterator::count), 0);
        }
    }

    #[test]
    fn a_stop_that_comes_too_late_leaves_the_screen_as_it_was() {
        let folder = Folder::new("late");
        let mut desk = Desk::with(Screen::Library, Options::default());
        let ids = |desk: &Desk| -> Vec<u64> { desk.app.state.sets.iter().map(|s| s.id).collect() };
        let before = ids(&desk);
        let options = folder.options(&modan2_library());
        let ctx = Context::default();
        desk.app.import = Import::new(&ctx, options.shelf, None);
        desk.wait_for_library();
        desk.app.import.open(&ctx, options.database);
        // The copy gets its name when it is finished.
        let copy = folder.file("shelf").join("copy-1");
        for _ in 0..600 {
            if copy.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(copy.exists());
        let running = desk.app.import.running.as_mut().expect("no frame since");
        running.opening.stop();
        running.stopping = true;
        desk.wait_for_library();
        check_panel(&desk);
        assert_eq!(ids(&desk), before);
        assert_eq!(desk.app.import.problem(), None);
        assert!(!desk.says("가져왔습니다"));
        // It would be opened at the next start, and not what the user was looking at.
        assert!(!copy.exists());
    }

    #[test]
    fn a_file_that_is_no_library_is_named_with_the_reason() {
        let folder = Folder::new("nonsense");
        let nonsense = folder.file("Modan2.db");
        std::fs::write(&nonsense, "nothing").expect("the file of the test");
        for database in [nonsense, folder.file("nowhere.db")] {
            let mut desk = Desk::with(Screen::Library, folder.options(&database));
            desk.wait_for_library();
            check_panel(&desk);
            assert!(desk.app.import.problem().is_some());
            assert!(desk.app.seen.contains_key("problem"));
            assert_eq!(desk.app.state.imported(), 0);
        }
    }

    #[test]
    fn the_last_copy_is_opened_if_the_given_library_cannot_be() {
        let folder = Folder::new("older");
        let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
        desk.wait_for_library();
        let copied = desk.app.state.imported();
        assert!(copied > 0);
        let missing = folder.options(&folder.file("nowhere.db"));
        let mut desk = Desk::with(Screen::Library, missing);
        desk.wait_for_library();
        assert_eq!((desk.app.state.imported(), desk.app.state.set), (copied, 0));
        assert!(desk.app.seen.contains_key("problem"));
        assert!(!desk.says("가져왔습니다"));
    }

    #[test]
    fn the_answer_of_the_file_dialog_is_awaited_without_the_button() {
        let folder = Folder::new("dialog");
        let mut desk = Desk::with(Screen::Library, Options::default());
        desk.app.import.shelf = Some(Shelf::at(folder.file("shelf")));
        desk.click(desk.at("open"));
        assert!(desk.app.import.asked);
        desk.app.import.asked = false;
        let mut answer = |answer: Answer| {
            let (sender, receiver) = channel();
            desk.app.import.dialog = Some(receiver);
            desk.frames(1);
            check_panel(&desk);
            sender.send(answer).expect("the panel is waiting");
            desk.frames(1);
            assert!(desk.app.import.dialog.is_none());
            desk.app.import.problem().map(str::to_owned)
        };
        assert_eq!(answer(Answer::Closed), None);
        let why = answer(Answer::Impossible).expect("the user must know the other way");
        assert!(why.contains("modan3-egui 경로/Modan2.db"));
        assert_eq!(answer(Answer::Chosen(modan2_library())), None);
        desk.wait_for_library();
        assert_eq!(desk.app.state.imported(), 2);
        assert_eq!(desk.app.state.set, 0);
    }

    #[test]
    fn closing_the_window_ends_an_import() {
        let folder = Folder::new("close");
        let options = folder.options(&modan2_library());
        let mut import = Import::new(&Context::default(), options.shelf, options.database);
        let start = std::time::Instant::now();
        import.close();
        assert!(start.elapsed() < Duration::from_secs(2) && !import.running());
    }
}
