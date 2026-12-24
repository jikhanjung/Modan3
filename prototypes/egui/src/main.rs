//! GUI prototype with egui (devlog P01, docs/design.md).
//! Usage: modan3-proto-egui [mesh.obj] [--theme dark|light] [--self-test DIR]
//! For pictures of the window also: [--size WxH] [--screen NAME] [--shot FILE]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod draw;
mod landmarks;
mod library;
mod models;
mod pictures;
mod scene;
mod self_test;
mod space;
mod start;
mod state;
mod theme;
mod widgets;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::process::ExitCode;

use eframe::egui::{self, Align, Key, Modifiers, Rect, Role, Sense, Stroke, Ui, pos2, vec2};
use modan3_core::error::Error;
use modan3_core::mesh::Mesh;

use state::{Screen, State};
use theme::{BODY, regular, strong};
use widgets::{Icon, text, text_within};

const SCREENS: [(Screen, &str); 3] = [
    (Screen::Library, "표본"),
    (Screen::Landmarks, "랜드마크"),
    (Screen::Space, "형상 공간"),
];

const BAR: f32 = 48.0;

#[derive(Default)]
struct Options {
    mesh: Option<(String, Mesh)>,
    notice: Option<String>,
    theme: Option<egui::Theme>,
    size: Option<[f32; 2]>,
    job: Option<self_test::Job>,
}

fn main() -> ExitCode {
    let options = read_options(std::env::args().skip(1));
    let size = options.size.unwrap_or([1440.0, 900.0]);
    let ask = options.job.is_none();
    // Taken when the window opens.
    let options = RefCell::new(Some(options));
    let opened = || options.borrow().is_none();
    start::run(ask, opened, |wgpu_options| {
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
    })
}

fn read_options(mut args: impl Iterator<Item = String>) -> Options {
    let mut options = Options::default();
    let mut screen = "library".to_owned();
    let mut shot = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_default();
        match arg.as_str() {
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
            "--shot" => shot = Some(value()),
            "--self-test" => options.job = Some(self_test::Job::all(value().into())),
            path => match open(path) {
                Ok(mesh) => options.mesh = Some((file_name(path), mesh)),
                // Shown in the window: on Windows nobody sees what a program prints.
                Err(e) => {
                    let name = file_name(path);
                    options.notice = Some(format!("{name} 파일을 열지 못했습니다. {e}"));
                }
            },
        }
    }
    if let Some(file) = shot {
        options.job = Some(self_test::Job::shot(screen, file.into()));
    }
    options
}

fn file_name(path: &str) -> String {
    let name = std::path::Path::new(path).file_name();
    name.map_or(path.to_owned(), |n| n.to_string_lossy().into_owned())
}

fn open(path: &str) -> Result<Mesh, String> {
    use std::io::ErrorKind;
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => "그런 파일이 없습니다.",
        ErrorKind::PermissionDenied => "읽을 권한이 없습니다.",
        ErrorKind::IsADirectory => "파일이 아니라 폴더입니다.",
        _ => "디스크에서 읽을 수 없습니다.",
    })?;
    let mesh = Mesh::from_obj(&String::from_utf8_lossy(&bytes)).map_err(|e| reason(&e))?;
    if !scene::fits(&mesh) {
        return Err("이 시제품이 다룰 수 있는 크기를 넘습니다.".to_owned());
    }
    if pictures::extent(&mesh).is_none() {
        return Err("모델의 크기가 0이거나 계산할 수 없을 만큼 큽니다.".to_owned());
    }
    Ok(mesh)
}

/// Why the core refused a model. It explains itself in English only.
fn reason(e: &Error) -> String {
    let known = |words: &str| match words {
        w if w.contains("no faces") => "면이 하나도 없습니다.",
        w if w.contains("finite") => "숫자가 아닌 좌표가 있습니다.",
        w if w.contains("does not exist") => "없는 꼭짓점을 쓰는 면이 있습니다.",
        _ => "OBJ 형식이 아닌 것 같습니다.",
    };
    match e {
        Error::Parse { line, .. } => format!("{line}번째 줄이 OBJ 형식에 맞지 않습니다."),
        Error::Invalid(words) => known(words).to_owned(),
        _ => known("").to_owned(),
    }
}

struct App {
    state: State,
    pictures: pictures::Pictures,
    /// `None` only in tests without a window.
    models: Option<models::Models>,
    library: library::Look,
    editor: landmarks::Look,
    space: space::Look,
    /// Why the file given at the start could not be opened.
    notice: Option<String>,
    /// Whether a text field had the keyboard when the frame began: the key that ends the typing
    /// must not do anything else.
    typing: bool,
    /// Where parts of the last frame were drawn, for the self-test.
    seen: HashMap<String, Rect>,
    job: Option<self_test::Job>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
        if let Some(mut job) = self.job.take() {
            job.step(ui.ctx(), self);
            self.job = Some(job);
        }
    }

    /// Where the pointer happens to be must not change what is saved.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.job.is_some() {
            input
                .events
                .retain(|e| !matches!(e, egui::Event::PointerMoved(_)));
        }
    }
}

impl App {
    fn new(ctx: &egui::Context, options: Options, models: Option<models::Models>) -> Self {
        theme::install(ctx);
        ctx.set_theme(match options.theme {
            Some(theme) => theme.into(),
            None => egui::ThemePreference::System,
        });
        let (name, mesh) = options.mesh.unzip();
        let state = State::new(name);
        let forms = state.study.entries.iter().map(|e| e.form).collect();
        Self {
            pictures: pictures::Pictures::new(ctx, forms, mesh),
            state,
            models,
            library: library::Look::default(),
            editor: landmarks::Look::default(),
            space: space::Look::default(),
            notice: options.notice,
            typing: false,
            seen: HashMap::new(),
            job: options.job,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let t = theme::of(ui.ctx());
        self.pictures.collect();
        self.seen.clear();
        self.typing = widgets::typing(ui.ctx());
        self.space.follow(self.state.sets[state::PHOTOS].selected);
        self.shortcuts(ui);
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, t.ground);
        let (bar, mut rest) = all.split_top_bottom_at_y(all.top() + BAR);
        widgets::pane(ui, bar, "bar", |ui| self.bar(ui, bar));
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
    }

    /// Undo and redo, where their buttons are, and not while something is being dragged.
    fn shortcuts(&mut self, ui: &Ui) {
        if self.typing || self.state.screen != Screen::Landmarks || self.holding(ui) {
            return;
        }
        let pressed = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.state.redo();
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.state.undo();
        }
    }

    /// Screens on the left, what is looked at in the middle, what can be done with it on the right.
    fn bar(&mut self, ui: &mut Ui, bar: Rect) {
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
        match self.state.screen {
            Screen::Library => {}
            Screen::Landmarks => self.editor_bar(ui, rest),
            Screen::Space => self.space_bar(ui, rest),
        }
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
    let height = best.size().y;
    ui.painter().galley(at, best, color);
    height
}
