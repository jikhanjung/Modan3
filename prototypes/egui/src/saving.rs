//! What the window says and does about saving: the state in the top bar, the notices below it,
//! Ctrl+S, and closing. The saving itself is in `modan3_study`.

use std::time::{Duration, Instant};

use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Color32, Context, Frame, Id, Key, Margin, Modal, Pos2, Rect, Ui, ViewportCommand, pos2,
    vec2,
};
use modan3_study::{Saving, Shelf, UNSAVED};

use crate::theme::{self, BODY, HEAD, regular, strong};
use crate::widgets::{self, CONTROL, Icon, Kind, text};
use crate::{App, library, note, note_height};

/// How long the window waits before it asks, and at its very end.
const MOST: Duration = Duration::from_secs(1);

/// How far the window is on its way to being closed.
#[derive(Default, Debug)]
pub enum Closing {
    #[default]
    Not,
    /// What is being written goes in at the end of the next frame in which nothing typed waits.
    Asked(Instant),
    /// All of it is being saved.
    Waiting(Instant),
    /// It could not all be saved, for this reason: the user is asked what to do.
    Question(String),
    /// Everything is saved, but something that is being opened has to come to its end.
    Stopping(Instant),
    /// Nothing is in the way any more.
    Free,
}

/// What the line below the top bar says.
#[derive(Debug)]
pub enum Notice {
    /// Something could not be saved. It goes by itself.
    Trouble(String),
    /// Something can never be saved.
    LeftOut(String),
    /// What the window itself has to say.
    Own(String),
}

impl Notice {
    fn words(&self) -> &str {
        match self {
            Self::Trouble(words) | Self::LeftOut(words) | Self::Own(words) => words,
        }
    }

    /// The room for the words in a line as wide as this.
    fn room(&self, width: f32) -> f32 {
        match self {
            // Without a button to close it.
            Self::Trouble(_) => width - 32.0,
            _ => width - 72.0,
        }
    }

    pub fn height(&self, ui: &Ui, width: f32) -> f32 {
        20.0 + note_height(ui, self.room(width), self.words())
    }
}

impl App {
    fn shelf(&self) -> Option<&Shelf> {
        self.import.shelf()
    }

    fn tell_shelf(&self, what: fn(&Shelf)) {
        if let Some(shelf) = self.shelf() {
            what(shelf);
        }
    }

    fn unsaved(&self) -> Option<String> {
        self.shelf().and_then(Shelf::unsaved)
    }

    /// How much of the top bar is kept free for the state of the chosen set, whatever that is.
    pub fn saving_room(&self, ui: &Ui) -> f32 {
        let possible: &[Saving] = match self.state.set().saving() {
            Saving::NotKept => &[Saving::NotKept],
            Saving::Elsewhere => &[],
            _ => &[
                Saving::Saved,
                Saving::Writing(Duration::MAX),
                Saving::Failed,
            ],
        };
        let words = possible.iter().filter_map(|s| s.words());
        let wide = words.map(|w| widgets::width(ui.painter(), w, regular(BODY)) + 12.0);
        wide.fold(0.0, f32::max)
    }

    /// How the chosen set is being saved, in letters that end there.
    pub fn show_saving(&mut self, ui: &Ui, end: Pos2) {
        let t = theme::of(ui.ctx());
        let saving = self.state.set().saving();
        let Some(words) = saving.words() else { return };
        let failed = saving == Saving::Failed;
        let ink = if failed { t.alert } else { t.quiet };
        let place = text(ui.painter(), end, Align::Max, words, regular(BODY), ink);
        self.seen.insert("saving".to_owned(), place);
    }

    /// Finds out what the line below the top bar has to say. While the pointer holds something it
    /// stays as it is, and so does everything below it.
    pub fn follow_notices(&mut self, ctx: &Context) {
        let (held, released) = ctx.input(|i| {
            let p = &i.pointer;
            let released = p.any_released();
            (p.any_down() || p.any_pressed() || released, released)
        });
        if held {
            if released {
                ctx.request_repaint();
            }
            return;
        }
        let shelf = self.shelf();
        let trouble = shelf.and_then(Shelf::trouble).map(Notice::Trouble);
        let left_out = || shelf.and_then(Shelf::left_out).map(Notice::LeftOut);
        let own = || self.notice.clone().map(Notice::Own);
        let line = trouble.or_else(left_out).or_else(own);
        let troubled = |line: &Option<Notice>| matches!(line, Some(Notice::Trouble(_)));
        if troubled(&self.line) && !troubled(&line) {
            // The folder is there again.
            self.pictures.try_again();
        }
        self.line = line;
    }

    pub fn show_notice(&mut self, ui: &mut Ui, line: Rect) {
        let t = theme::of(ui.ctx());
        let Some(notice) = &self.line else { return };
        ui.painter().rect_filled(line, 0.0, t.side);
        let at = line.min + vec2(16.0, 10.0);
        let room = notice.room(line.width());
        let height = note(ui, at, room, notice.words(), t.alert);
        let place = Rect::from_min_size(at, vec2(room, height));
        self.seen.insert("notice".to_owned(), place);
        if let Notice::Trouble(_) = notice {
            return;
        }
        let close = pos2(line.right() - 24.0, line.top() + 20.0);
        let button = widgets::icon_button(ui, close, Icon::Close, "알림 닫기", true);
        self.seen.insert("close notice".to_owned(), button.rect);
        if button.clicked() {
            match notice {
                Notice::LeftOut(_) => self.tell_shelf(Shelf::forget_left_out),
                _ => self.notice = None,
            }
            ui.ctx().request_repaint();
        }
    }

    /// Puts everything in that is being written, as if something else had been pressed.
    pub fn settle(&mut self) {
        self.settle_cell();
        self.settle_names();
        self.settle_number();
    }

    /// Ctrl+S. Call when all is drawn: the fields have taken in what was typed before it.
    pub fn save(&mut self, ctx: &Context) {
        let named = self.library.names_one();
        self.settle();
        if named {
            // What is still being composed is in the name of the new variable already.
            TextEditState::default().store(ctx, library::new_name_id());
        }
        self.tell_shelf(Shelf::retry);
    }

    /// Looks whether the window is to be closed, and closes it as soon as everything is saved.
    /// Call before every frame, also if none can be drawn.
    pub fn follow_closing(&mut self, ctx: &Context) {
        let (asked, hidden) = ctx.input(|i| {
            let window = i.viewport();
            (window.close_requested(), window.minimized == Some(true))
        });
        let show = || {
            if hidden {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        };
        if asked && !matches!(self.closing, Closing::Free) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if let Closing::Not = self.closing {
                self.closing = Closing::Asked(Instant::now());
            }
            show();
        }
        let unsaved = self.unsaved();
        match &self.closing {
            Closing::Not | Closing::Free => return,
            // A window that cannot be brought back gets no frame.
            Closing::Asked(since) if since.elapsed() >= MOST / 2 => self.finish_writing(),
            Closing::Waiting(since) => match unsaved {
                None => self.stop_opening(),
                Some(why) if since.elapsed() >= MOST => {
                    // The keyboard is for the answer.
                    self.put_down();
                    self.closing = Closing::Question(why);
                    show();
                }
                Some(_) => {}
            },
            Closing::Question(_) => match unsaved {
                None => self.stop_opening(),
                Some(why) => self.closing = Closing::Question(why),
            },
            Closing::Stopping(since) if self.import.ended() || since.elapsed() >= MOST => {
                self.closing = Closing::Free;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Closing::Asked(_) | Closing::Stopping(_) => {}
        }
        let soon = match self.closing {
            // The keeper calls whenever something has changed.
            Closing::Question(_) => 5 * MOST,
            _ => Duration::from_millis(10),
        };
        ctx.request_repaint_after(soon);
    }

    /// What is being written goes in, and then all of it has to be saved.
    fn finish_writing(&mut self) {
        self.settle();
        self.tell_shelf(Shelf::retry);
        self.closing = Closing::Waiting(Instant::now());
    }

    fn stop_opening(&mut self) {
        // Something may have been typed since then.
        self.settle();
        if self.unsaved().is_none() {
            self.import.stop();
            self.closing = Closing::Stopping(Instant::now());
        }
    }

    /// Call when all is drawn.
    pub fn end_frame(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if std::mem::take(&mut self.saving) {
            self.save(ctx);
            ctx.request_repaint();
        }
        match self.closing {
            // What was typed before the window was to be closed goes in first, one row after the
            // other.
            Closing::Asked(_) | Closing::Waiting(_) | Closing::Stopping(_)
                if self.keyboard.is_behind() =>
            {
                self.closing = Closing::Asked(Instant::now());
            }
            Closing::Asked(_) => {
                self.finish_writing();
                ctx.request_repaint();
            }
            _ => {}
        }
        if let Some(after) = self.shelf().and_then(Shelf::look_again) {
            ctx.request_repaint_after(after);
        }
    }

    /// Whether the question lies over everything else, which must not hear what is typed then.
    pub fn is_asking(&self) -> bool {
        matches!(self.closing, Closing::Question(_))
    }

    /// Asks what to do with what is not saved.
    pub fn question(&mut self, ui: &Ui) {
        const WIDTH: f32 = 400.0;
        const GAP: f32 = 8.0;
        let Closing::Question(why) = &self.closing else {
            return;
        };
        let id = Id::unique("not saved");
        let t = theme::of(ui.ctx());
        let modal = Modal::new(id)
            .area(Modal::default_area(id).fade_in(false))
            .backdrop_color(Color32::from_black_alpha(120))
            .frame(Frame::popup(ui.style()).inner_margin(Margin::same(24)));
        let answers = [
            ("다시 해 보기", Kind::Primary, "try again"),
            ("저장하지 않고 닫기", Kind::Raised, "close anyway"),
            ("돌아가기", Kind::Raised, "go back"),
        ];
        let mut places = Vec::new();
        let shown = modal.show(ui.ctx(), |ui| {
            let height = note_height(ui, WIDTH, why);
            let size = vec2(WIDTH, 24.0 + GAP + height + 24.0 + CONTROL);
            let (all, _) = ui.allocate_exact_size(size, eframe::egui::Sense::hover());
            let at = pos2(all.left(), all.top() + 12.0);
            text(ui.painter(), at, Align::Min, UNSAVED, strong(HEAD), t.text);
            let at = pos2(all.left(), all.top() + 24.0 + GAP);
            note(ui, at, WIDTH, why, t.text);
            let mut x = all.left();
            let mut answer = None;
            for (k, (words, kind, name)) in answers.into_iter().enumerate() {
                let font = if k == 0 { strong(BODY) } else { regular(BODY) };
                let width = widgets::width(ui.painter(), words, font) + 24.0;
                let min = pos2(x, all.bottom() - CONTROL);
                let rect = Rect::from_min_size(min, vec2(width.ceil(), CONTROL));
                let r = widgets::button(ui, rect, words, kind);
                if k == 0 && ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.clicked() {
                    answer = Some(k);
                }
                places.push((name, rect));
                x = rect.right() + GAP;
            }
            answer
        });
        for (name, rect) in places {
            self.seen.insert(name.to_owned(), rect);
        }
        let back = ui.input(|i| i.key_pressed(Key::Escape));
        match shown.inner {
            Some(0) => self.tell_shelf(Shelf::retry),
            Some(1) => {
                self.tell_shelf(Shelf::give_up);
                self.given_up = true;
            }
            Some(_) => self.closing = Closing::Not,
            None if back => self.closing = Closing::Not,
            None => return,
        }
        ui.ctx().request_repaint();
    }

    /// The window is gone, also if nobody could be asked: what is written goes in and gets a
    /// moment to be saved.
    pub fn finish(&mut self) {
        self.settle();
        if !self.given_up
            && let Some(Err(why)) = self.shelf().map(|s| s.wait(MOST))
        {
            log::error!("closed without saving everything: {why}");
        }
        self.import.close();
    }
}
