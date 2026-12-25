//! GUI prototype with egui (devlog P01, docs/design.md).
//! Usage: modan3-proto-egui [FILE] [--theme dark|light] [--self-test DIR]
//! FILE is a Modan2 library (Modan2.db) to import, or a model (OBJ) to look at. Without one the
//! library that was imported last is there again.
//! For pictures of the window also: [--size WxH] [--screen NAME[:SPECIMEN]] [--set N] [--shot FILE]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod draw;
mod landmarks;
mod library;
mod models;
mod opening;
mod pictures;
mod scene;
mod self_test;
mod sketch;
mod space;
mod start;
mod state;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui::{self, Align, Key, Modifiers, Rect, Role, Sense, Stroke, Ui, pos2, vec2};
use modan3_study::{Set, Shelf};

use state::{Screen, State};
use theme::{BODY, regular, strong};
use widgets::{CONTROL, Icon, text, text_within};

const SCREENS: [(Screen, &str); 3] = [
    (Screen::Library, "표본"),
    (Screen::Landmarks, "랜드마크"),
    (Screen::Space, "형상 공간"),
];

const BAR: f32 = 48.0;

#[derive(Default)]
struct Options {
    /// Of a model that was given.
    opened: Option<Set>,
    /// A library that was given.
    database: Option<PathBuf>,
    shelf: Option<Shelf>,
    notice: Option<String>,
    theme: Option<egui::Theme>,
    size: Option<[f32; 2]>,
    job: Option<self_test::Job>,
}

fn main() -> ExitCode {
    let options = read_options(std::env::args_os().skip(1));
    let size = options.size.unwrap_or([1440.0, 900.0]);
    let ask = options.job.is_none();
    // Taken when the window opens.
    let options = RefCell::new(Some(options));
    let opened = || options.borrow().is_none();
    let code = start::run(ask, opened, |wgpu_options| {
        let native = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size(size)
                .with_min_inner_size([1100.0, 700.0]),
            renderer: eframe::Renderer::Wgpu,
            wgpu_options,
            ..Default::default()
        };
        eframe::run_native(
            "Modan3 prototype (egui)",
            native,
            Box::new(|cc| {
                let graphics = cc
                    .wgpu_render_state
                    .as_ref()
                    .ok_or("wgpu is not available")?;
                let models = models::Models::new(graphics.clone());
                let mut options = options.take().ok_or("the window was open before")?;
                let adapter = graphics.adapter.get_info();
                log::info!("opened with {adapter:?}");
                if options.job.is_some() {
                    println!("{adapter:?}");
                } else if adapter.device_type == eframe::wgpu::DeviceType::Cpu {
                    let slow = "그래픽 카드를 쓰지 못해 화면이 느릴 수 있습니다.";
                    options.notice.get_or_insert_with(|| slow.to_owned());
                }
                Ok(Box::new(App::new(&cc.egui_ctx, options, Some(models))))
            }),
        )
    });
    self_test::clean();
    code
}

/// The names of files need not be readable as text.
fn read_options(mut args: impl Iterator<Item = OsString>) -> Options {
    let mut options = Options::default();
    let mut screen = "library".to_owned();
    let mut set = None;
    let mut shot = None;
    let mut test = None;
    while let Some(arg) = args.next() {
        let mut file = || args.next().unwrap_or_default();
        let mut value = || file().to_string_lossy().into_owned();
        match &*arg.to_string_lossy() {
            "--theme" => {
                options.theme = Some(if value() == "light" {
                    egui::Theme::Light
                } else {
                    egui::Theme::Dark
                });
            }
            "--size" => {
                let numbers: Vec<f32> = value().split('x').filter_map(|v| v.parse().ok()).collect();
                options.size = numbers.try_into().ok();
            }
            "--screen" => screen = value(),
            "--set" => set = value().parse().ok(),
            "--shot" => shot = Some(PathBuf::from(file())),
            "--self-test" => test = Some(PathBuf::from(file())),
            _ if is_database(Path::new(&arg)) => options.database = Some(arg.into()),
            _ => match open(Path::new(&arg)) {
                Ok(set) => options.opened = Some(set),
                // Shown in the window: on Windows nobody sees what a program prints.
                Err(why) => options.notice = Some(why),
            },
        }
    }
    let library = options.database.is_some();
    options.job = match (shot, test) {
        (Some(file), _) => Some(self_test::Job::shot(screen, set, file)),
        (None, Some(dir)) => Some(self_test::Job::all(dir, library)),
        (None, None) => None,
    };
    options.shelf = match &options.job {
        None => Shelf::usual(),
        // Never the library that the user works with.
        Some(_) if library => Some(Shelf::at(self_test::folder())),
        Some(job) if job.shows_shelf() => Shelf::usual(),
        Some(_) => None,
    };
    options
}

fn is_database(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("db"))
}

/// A model as a set with one specimen, or for the user why not.
fn open(path: &Path) -> Result<Set, String> {
    let set = modan3_study::opened(path);
    let set = set.and_then(|set| {
        let model = set.entries.first().and_then(|e| e.model.as_ref());
        if let Some(model) = model {
            pictures::checked(&*model.mesh()?)?;
        }
        Ok(set)
    });
    set.map_err(|why| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy();
        format!("{name} 파일을 열지 못했습니다. {why}")
    })
}

struct App {
    state: State,
    pictures: pictures::Pictures,
    /// `None` only in tests without a window.
    models: Option<models::Models>,
    sketches: sketch::Sketches,
    import: opening::Import,
    library: library::Look,
    editor: landmarks::Look,
    space: space::Look,
    /// How the other sets were last looked at in the library and in the space of shapes.
    looks: HashMap<u64, (library::Look, space::Look)>,
    /// The set to which the ones above belong. All these by [`Set::id`].
    showing: u64,
    /// Whether the user has done anything yet.
    touched: bool,
    /// Why the file given at the start could not be opened.
    notice: Option<String>,
    /// Whether a text field had the keyboard when the frame began: the key that ends the typing
    /// must not do anything else.
    typing: bool,
    keyboard: library::Keyboard,
    /// Where parts of the last frame were drawn, for the self-test.
    seen: HashMap<String, Rect>,
    job: Option<self_test::Job>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.show(ui);
        self.import.show_dialog(ui.ctx(), frame);
        if let Some(mut job) = self.job.take() {
            job.step(ui.ctx(), self);
            self.job = Some(job);
        }
    }

    fn on_exit(&mut self) {
        self.import.close();
    }

    /// Where the pointer happens to be must not change what is saved.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(job) = &mut self.job {
            input
                .events
                .retain(|e| !matches!(e, egui::Event::PointerMoved(_)));
            input.events.extend(job.events());
        }
    }
}

impl App {
    fn new(ctx: &egui::Context, options: Options, models: Option<models::Models>) -> Self {
        theme::install(ctx);
        // Larger points would leave less room than the screens need, whatever the size of the
        // window.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        ctx.set_theme(match options.theme {
            Some(theme) => theme.into(),
            None => egui::ThemePreference::System,
        });
        // Who names a model wants to see that, not what was imported some other day.
        let touched = options.opened.is_some();
        let state = State::new(options.opened);
        let ids = state.sets.iter().map(|s| s.id).collect();
        Self {
            pictures: pictures::Pictures::new(ctx, ids),
            models,
            sketches: sketch::Sketches::default(),
            import: opening::Import::new(ctx, options.shelf, options.database),
            library: library::Look::new(state.set()),
            editor: landmarks::Look::default(),
            space: space::Look::new(state.set()),
            looks: HashMap::new(),
            showing: state.set().id,
            touched,
            state,
            notice: options.notice,
            typing: false,
            keyboard: library::Keyboard::default(),
            seen: HashMap::new(),
            job: options.job,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let t = theme::of(ui.ctx());
        self.pictures.collect();
        self.listen(ui.ctx());
        self.seen.clear();
        self.typing = widgets::typing(ui.ctx());
        self.arrive(ui);
        self.shortcuts(ui);
        self.follow_set();
        if self.state.screen != Screen::Library {
            self.put_down();
        }
        self.space.follow(self.state.selected());
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, t.ground);
        let (bar, mut rest) = all.split_top_bottom_at_y(all.top() + BAR);
        let screen = self.state.screen;
        let undo = widgets::pane(ui, bar, "bar", |ui| self.bar(ui, bar));
        // The cell in hand first takes in what was typed, however soon after it the screen was
        // changed.
        let next = std::mem::replace(&mut self.state.screen, screen);
        let left = next != screen && self.library.cells.hand().is_some();
        if !left {
            self.state.screen = next;
        }
        if self.notice.is_some() {
            let (line, below) = rest.split_top_bottom_at_y(rest.top() + 40.0);
            widgets::pane(ui, line, "notice", |ui| self.show_notice(ui, line));
            rest = below;
        }
        ui.painter()
            .hline(rest.x_range(), rest.top() - 0.5, Stroke::new(1.0, t.line));
        match self.state.screen {
            Screen::Library => widgets::pane(ui, rest, "library", |ui| self.library(ui, rest)),
            Screen::Landmarks => widgets::pane(ui, rest, "editor", |ui| self.editor(ui, rest)),
            Screen::Space => widgets::pane(ui, rest, "space", |ui| self.space(ui, rest)),
        }
        if left {
            self.put_down();
            self.state.screen = next;
            ui.ctx().request_repaint();
        }
        if let Some(again) = undo {
            // After the press on the button, if both came in this frame: that puts the cell down.
            self.take_back(again);
            ui.ctx().request_repaint();
        }
        if self.state.screen != Screen::Landmarks {
            self.editor.refused = None;
        }
        self.end_listening(ui.ctx());
        self.pictures.settle();
        if let Some(models) = &mut self.models {
            models.settle(&self.pictures.solids().collect());
        }
    }

    /// Takes over the sets of a library as soon as it is read.
    fn arrive(&mut self, ui: &Ui) {
        use egui::Event;
        self.touched |= ui.input(|i| {
            let done = |e: &Event| {
                matches!(
                    e,
                    Event::PointerButton { .. } | Event::Key { .. } | Event::Text(_)
                )
            };
            i.events.iter().any(done)
        });
        let Some((sets, asked)) = self.import.collect(ui.ctx()) else {
            return;
        };
        self.state.import(sets, asked || !self.touched);
        let alive: HashSet<u64> = self.state.sets.iter().map(|s| s.id).collect();
        self.sketches.keep(&alive);
        self.looks.retain(|id, _| alive.contains(id));
        if let Some(models) = &mut self.models {
            models.keep(&alive);
        }
        self.pictures.keep(alive);
    }

    /// Every set is looked at in its own way: call when another one may have been chosen.
    fn follow_set(&mut self) {
        let set = self.state.set();
        if set.id == self.showing {
            return;
        }
        let id = set.id;
        self.put_down();
        self.hide_variables();
        let set = self.state.set();
        let known = self.looks.remove(&id);
        let (library, space) =
            known.unwrap_or_else(|| (library::Look::new(set), space::Look::new(set)));
        let before = std::mem::replace(&mut self.showing, set.id);
        let library = std::mem::replace(&mut self.library, library);
        // The sheet or the table is one choice for all sets.
        self.library.table = library.table;
        let space = std::mem::replace(&mut self.space, space);
        if self.state.sets.iter().any(|s| s.id == before) {
            self.looks.insert(before, (library, space));
        }
    }

    /// Undo and redo, where their buttons are, and not while something is being dragged. A cell in
    /// hand listens to them itself.
    fn shortcuts(&mut self, ui: &Ui) {
        if self.typing || self.state.screen == Screen::Space || self.holding(ui) {
            return;
        }
        let pressed = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.undo(true);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.undo(false);
        }
    }

    /// Takes back what was done last on this screen, or does it `again`.
    fn undo(&mut self, again: bool) {
        match (self.state.screen, again) {
            (Screen::Library, _) => self.take_back(again),
            (_, true) => self.state.redo(),
            (_, false) => self.state.undo(),
        }
    }

    /// Screens on the left, what is looked at in the middle, what can be done with it on the right.
    /// Says whether a change of a table is to be taken back, or to be done again.
    fn bar(&mut self, ui: &mut Ui, bar: Rect) -> Option<bool> {
        let t = theme::of(ui.ctx());
        let mut x = bar.left() + 8.0;
        for (screen, name) in SCREENS {
            let width = widgets::width(ui.painter(), name, strong(BODY)) + 24.0;
            let rect = Rect::from_min_size(pos2(x, bar.top()), vec2(width, BAR));
            x += width;
            let r = ui.interact(rect, ui.scope_id().with(name), Sense::click());
            if r.clicked() {
                self.state.screen = screen;
            }
            let on = self.state.screen == screen;
            let (font, ink) = match (on, r.hovered()) {
                (true, _) => (strong(BODY), t.text),
                (false, true) => (regular(BODY), t.text),
                (false, false) => (regular(BODY), t.quiet),
            };
            text(ui.painter(), rect.center(), Align::Center, name, font, ink);
            if on {
                let under = rect.shrink2(vec2(12.0, 0.0)).x_range();
                let line = Rect::from_x_y_ranges(under, bar.bottom() - 3.0..=bar.bottom() - 1.0);
                ui.painter().rect_filled(line, 1.0, t.hand);
            }
            widgets::focus_ring(ui, &r, rect.shrink2(vec2(4.0, 8.0)), 6.0);
            widgets::describe(&r, Role::Tab, name, Some(on));
        }
        let end = pos2(bar.right() - 24.0, bar.center().y);
        let (tip, other) = match ui.ctx().theme() {
            egui::Theme::Dark => ("밝은 테마", egui::Theme::Light),
            egui::Theme::Light => ("어두운 테마", egui::Theme::Dark),
        };
        if widgets::icon_button(ui, end, Icon::Theme, tip, true).clicked() {
            ui.ctx().set_theme(other);
        }
        let rest = Rect::from_x_y_ranges(x + 8.0..=end.x - 24.0, bar.y_range());
        let mut undo = None;
        match self.state.screen {
            Screen::Library => {
                let end = pos2(rest.right() - 16.0, rest.center().y);
                // What is being written is the last change as soon as the button is pressed.
                let fresh = self.unfinished();
                let [back, again] = [false, true].map(|again| self.state.can_take_back(again));
                let can = [back || fresh, again && !fresh];
                for (name, x) in [("undo", end.x - CONTROL), ("redo", end.x)] {
                    let place = Rect::from_center_size(pos2(x, end.y), vec2(CONTROL, CONTROL));
                    self.seen.insert(name.to_owned(), place);
                }
                undo = widgets::undo_buttons(ui, end, can);
            }
            Screen::Landmarks => self.editor_bar(ui, rest),
            Screen::Space => self.space_bar(ui, rest),
        }
        undo
    }

    fn show_notice(&mut self, ui: &mut Ui, line: Rect) {
        let t = theme::of(ui.ctx());
        let Some(notice) = &self.notice else { return };
        ui.painter().rect_filled(line, 0.0, t.side);
        let at = line.left_center() + vec2(16.0, 0.0);
        let width = line.width() - 72.0;
        let r = text_within(
            ui.painter(),
            at,
            Align::Min,
            width,
            notice,
            regular(BODY),
            t.alert,
        );
        self.seen.insert("notice".to_owned(), r);
        let close = line.right_center() - vec2(24.0, 0.0);
        if widgets::icon_button(ui, close, Icon::Close, "알림 닫기", true).clicked() {
            self.notice = None;
        }
    }
}

/// Widths of the panels at the sides. Only the right one grows with the window, by this share of
/// it and up to this limit.
fn sides(all: Rect, share: f32, limit: f32) -> (f32, f32) {
    (240.0, (share * all.width()).round().clamp(320.0, limit))
}

/// Between the edge of a panel and what is in it.
const PAD: f32 = 16.0;

/// The ground of a side panel with the line towards the middle.
fn side_panel(ui: &Ui, rect: Rect, left: bool) {
    let t = theme::of(ui.ctx());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, t.side);
    let x = if left {
        rect.right() - 0.5
    } else {
        rect.left() + 0.5
    };
    p.vline(x, rect.y_range(), Stroke::new(1.0, t.line));
}

/// An explanation, broken into as many lines as it needs, all of about the same length so that no
/// word stands alone in the last one. Returns its height.
fn note(ui: &Ui, at: egui::Pos2, width: f32, words: &str, color: egui::Color32) -> f32 {
    let lines = note_lines(ui, width, words, color);
    let height = lines.size().y;
    ui.painter().galley(at, lines, color);
    height
}

fn note_height(ui: &Ui, width: f32, words: &str) -> f32 {
    note_lines(ui, width, words, egui::Color32::WHITE).size().y
}

fn note_lines(ui: &Ui, width: f32, words: &str, color: egui::Color32) -> Arc<egui::Galley> {
    let lay = |width: f32| {
        let mut job = egui::text::LayoutJob::simple(words.to_owned(), regular(BODY), color, width);
        for section in &mut job.sections {
            section.format.line_height = Some(20.0);
        }
        ui.painter().layout_job(job)
    };
    let mut best = lay(width);
    let lines = best.rows.len();
    let mut narrower = width - 8.0;
    while lines > 1 && narrower > 0.5 * width {
        let next = lay(narrower);
        if next.rows.len() > lines {
            break;
        }
        best = next;
        narrower -= 8.0;
    }
    best
}
