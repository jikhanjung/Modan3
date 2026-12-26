//! `--self-test DIR`: goes through the screens, saves what was drawn to DIR and exits with 0
//! only if everything was there. The release workflow runs it on the packaged programs.
//! `--shot FILE` saves a single screen. With a library both first import it into a folder of their
//! own, and the self-test looks at it too.

use std::collections::{HashSet, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{
    Color32, ColorImage, Context, Event, FontId, Key, Modifiers, PointerButton, Pos2, Rangef, Rect,
    Vec2,
};

use modan3_core::library::{LandmarkValue, Library, Trace};
use modan3_study::{Field, Mark, Set, Shelf, points};

use crate::App;
use crate::landmarks::DOT_OF_FOUR;
use crate::opening::Import;
use crate::scene::Camera;
use crate::state::{Marks as _, Screen};
use crate::theme::{self, Theme};

/// Frames without anything still being made before a screen is looked at.
const SETTLE: u32 = 6;

type Shot = Arc<Mutex<Option<Arc<ColorImage>>>>;

/// What a user does. A place has the name that it has in [`App::seen`].
enum Act {
    Press(&'static str),
    Write(&'static str),
    Enter,
}

const NEW_VARIABLE: &str = "시험 변수";
const NEW_VALUE: &str = "시험 산지";

/// On the screen `edited-table` before the picture is taken: a new variable, and a value of it in
/// the fourth specimen. In a narrow window the columns of others may have made room for it.
const EDITS: [Act; 7] = [
    Act::Press("variables"),
    Act::Press("new variable"),
    Act::Write(NEW_VARIABLE),
    Act::Enter,
    Act::Press("value 2 3"),
    Act::Write(NEW_VALUE),
    Act::Enter,
];
/// After it both are taken back.
const UNDOES: [Act; 2] = [Act::Press("undo"), Act::Press("undo")];

/// In a library of its own: a value, a new variable, and a note that is taken back.
const WRITTEN: [Act; 11] = [
    Act::Press("value 0 3"),
    Act::Write(NEW_VALUE),
    Act::Enter,
    Act::Press("variables"),
    Act::Press("new variable"),
    Act::Write(NEW_VARIABLE),
    Act::Enter,
    Act::Press("note 1"),
    Act::Write("이 메모는 되돌립니다"),
    Act::Enter,
    Act::Press("undo"),
];
/// A coordinate of the landmark in hand, and the number of semi-landmarks of a curve.
const PLACED: [Act; 4] = [
    Act::Press("field x"),
    Act::Write("7"),
    Act::Enter,
    Act::Press("more 0"),
];

/// How far the library is that is changed and opened again.
enum Round {
    Begin,
    Opened,
    Write(String),
    Place(String),
    Save(Instant),
    /// What was in it when it was let go, and since when it is to be opened again.
    Again(String, Instant),
    Compare(String, Instant),
}

pub struct Job {
    /// Name and file of each screen still to come, the next one at the end.
    screens: Vec<(String, PathBuf)>,
    check: bool,
    /// The set to look at, unless the screen has its own.
    set: Option<usize>,
    calm: u32,
    shot: Shot,
    /// For the next frames, as if they came from the system.
    events: VecDeque<Vec<Event>>,
    /// How many acts of this screen are done, and the frames since then.
    acts: (usize, u32),
    /// The table as it was, once it has been edited and looked at.
    before: Option<String>,
    looked_at: bool,
    round: Round,
}

/// Where a library that is only looked at for a test or a picture is imported to.
pub fn folder() -> PathBuf {
    std::env::temp_dir().join(format!("modan3-egui-{}", std::process::id()))
}

/// Removes that again.
pub fn clean() {
    let folder = folder();
    for _ in 0..20 {
        // On Windows a file that is just being read cannot be removed.
        if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl Job {
    /// `library` says whether there is an imported one to look at.
    pub fn all(dir: PathBuf, library: bool) -> Self {
        let mut names = vec![
            "library",
            "table",
            "edited-table",
            "landmarks",
            "3d",
            "3d-perspective",
            "space",
        ];
        if library {
            names.extend([
                "imported-library",
                "imported-landmarks",
                "imported-space",
                "imported-3d",
            ]);
        }
        // Last, since it takes the place of a library that was imported.
        names.extend(["saved", "saved-again"]);
        let screens = names.iter().rev();
        let file = |n: &str| dir.join(format!("egui-{n}.ppm"));
        let screens = screens.map(|n| ((*n).to_owned(), file(n))).collect();
        Self::new(screens, None, true)
    }

    pub fn shot(screen: String, set: Option<usize>, file: PathBuf) -> Self {
        Self::new(vec![(screen, file)], set, false)
    }

    /// Whether the library that was imported last may be in the picture.
    pub fn shows_shelf(&self) -> bool {
        !self.check && std::env::var_os("MODAN3_PROTOTYPE_DATA").is_some()
    }

    fn new(screens: Vec<(String, PathBuf)>, set: Option<usize>, check: bool) -> Self {
        // A window that never gets a frame would otherwise wait for ever.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(180));
            finish(Err("no result after 180 s".to_owned()));
        });
        Self {
            screens,
            check,
            set,
            calm: 0,
            shot: Shot::default(),
            events: VecDeque::new(),
            acts: (0, 0),
            before: None,
            looked_at: false,
            round: Round::Begin,
        }
    }

    /// What the window gets in the next frame.
    pub fn events(&mut self) -> Vec<Event> {
        self.events.pop_front().unwrap_or_default()
    }

    /// Does the next of these things once the one before can be seen. `false` if none is left.
    fn act(&mut self, app: &App, acts: &[Act]) -> Result<bool, String> {
        self.acts.1 += 1;
        // Something that opens is not there before it was drawn.
        if !self.events.is_empty() || self.acts.1 < 4 {
            return Ok(true);
        }
        let Some(act) = acts.get(self.acts.0) else {
            return Ok(false);
        };
        self.acts = (self.acts.0 + 1, 0);
        let down_and_up = [true, false];
        match act {
            Act::Press(name) => {
                let place = app.seen.get(*name);
                let pos = place
                    .ok_or(format!("{name} is not on the screen"))?
                    .center();
                self.events.push_back(vec![Event::PointerMoved(pos)]);
                self.events.extend(down_and_up.map(|pressed| {
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }]
                }));
                self.events.push_back(vec![Event::PointerGone]);
            }
            Act::Write(words) => {
                self.events
                    .push_back(vec![Event::Text((*words).to_owned())]);
            }
            Act::Enter => self.events.extend(down_and_up.map(|pressed| {
                vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]
            })),
        }
        Ok(true)
    }

    /// Edits the table, or takes that back once it was looked at. `false` when all is done.
    fn edit(&mut self, app: &App) -> Result<bool, String> {
        if self.before.is_none() {
            self.before = Some(contents(app));
        }
        if !self.looked_at {
            return self.act(app, &EDITS);
        }
        if self.act(app, &UNDOES)? {
            return Ok(true);
        }
        let same = self.before.take() == Some(contents(app));
        if !same || app.state.can_take_back(false) {
            return Err("the table is not as it was".to_owned());
        }
        Ok(false)
    }

    /// Changes a library as a user does, lets it go and opens it again. `false` as long as there
    /// is nothing to look at.
    fn go_round(&mut self, ctx: &Context, app: &mut App) -> Result<bool, String> {
        const LONGEST: Duration = Duration::from_secs(30);
        let folder = folder().join("round");
        let own = |app: &App| match (app.state.imported(), app.state.sets.first()) {
            (1, Some(set)) => Ok(set.writable()),
            (n, _) => Err(format!("{n} sets instead of one")),
        };
        let mut ready = false;
        self.round = match std::mem::replace(&mut self.round, Round::Begin) {
            Round::Begin => {
                invent(&folder.join("copy-1")).map_err(|e| e.to_string())?;
                exchange(ctx, app, Some(Shelf::at(folder)));
                Round::Opened
            }
            Round::Opened => {
                own(app)??;
                app.state.choose_set(0);
                app.state.screen = Screen::Library;
                app.follow_set();
                app.library.table = true;
                self.acts = (0, 0);
                Round::Write(contents(app))
            }
            Round::Write(before) if self.act(app, &WRITTEN)? => Round::Write(before),
            Round::Write(before) => {
                let set = app.state.set();
                let new = set.variables.last().map(|v| v.name.as_str());
                let written = set.text(3, Field::Value(0)) == NEW_VALUE;
                if new != Some(NEW_VARIABLE) || !written || !set.text(1, Field::Note).is_empty() {
                    return Err("what was typed is not in the table".to_owned());
                }
                app.state.screen = Screen::Landmarks;
                app.state.choose(0);
                app.state.mark = Some(1);
                self.acts = (0, 0);
                Round::Place(before)
            }
            Round::Place(before) if self.act(app, &PLACED)? => Round::Place(before),
            Round::Place(before) => {
                let old = Mark::At([40.0, 50.0, 0.0]);
                if app.state.item().landmarks[1] == old || app.state.semi(0) != 11 {
                    return Err("the landmark or the curve is as it was".to_owned());
                }
                if before == contents(app) {
                    return Err("nothing has changed".to_owned());
                }
                Round::Save(Instant::now())
            }
            Round::Save(since) => match app.import.shelf().and_then(Shelf::unsaved) {
                Some(why) if since.elapsed() > LONGEST => return Err(why),
                Some(_) => Round::Save(since),
                None => {
                    ready = true;
                    Round::Again(contents(app), Instant::now())
                }
            },
            Round::Again(kept, since) => {
                exchange(ctx, app, Some(Shelf::at(folder)));
                Round::Compare(kept, since)
            }
            Round::Compare(kept, since) => {
                app.state.choose_set(0);
                app.state.screen = Screen::Library;
                app.follow_set();
                app.library.table = true;
                match own(app)? {
                    Err(why) if since.elapsed() > LONGEST => return Err(why.to_owned()),
                    // The end of the one before may take a moment.
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(100));
                        Round::Again(kept, since)
                    }
                    Ok(()) if app.state.can_undo() || app.state.can_take_back(false) => {
                        return Err("there is something to be taken back".to_owned());
                    }
                    Ok(()) => {
                        let now = contents(app);
                        if now != kept {
                            return Err(format!("it was\n{kept}\nand now it is\n{now}"));
                        }
                        ready = true;
                        Round::Begin
                    }
                }
            }
        };
        Ok(ready)
    }

    fn next_screen(&mut self) {
        self.calm = 0;
        self.acts = (0, 0);
        self.looked_at = false;
        self.screens.pop();
    }

    /// Call once per frame, after it has been drawn.
    pub fn step(&mut self, ctx: &Context, app: &mut App) {
        ctx.request_repaint();
        let Some((name, file)) = self.screens.last().cloned() else {
            return;
        };
        if app.import.running() {
            return;
        }
        if let Some(why) = app.import.problem() {
            finish(Err(why.to_owned()));
        }
        if self.calm == 0 {
            let ready = if self.check && name.starts_with("saved") {
                self.go_round(ctx, app)
            } else {
                open(app, &name, self.set).map(|()| true)
            };
            match ready {
                Ok(true) => {}
                Ok(false) => return,
                Err(e) => finish(Err(format!("{name}: {e}"))),
            }
        }
        if self.calm > 0 && name == "edited-table" {
            match self.edit(app) {
                Ok(true) => return,
                Ok(false) if self.looked_at => return self.next_screen(),
                Ok(false) => {}
                Err(e) => finish(Err(format!("{name}: {e}"))),
            }
        }
        self.calm += 1;
        if self.calm < SETTLE && app.pictures.waiting() > 0 {
            self.calm = 1;
        }
        if self.calm == SETTLE {
            let shot = self.shot.clone();
            ctx.request_screenshot(move |image| {
                *shot.lock().unwrap_or_else(PoisonError::into_inner) = Some(image);
            });
        }
        let image = self
            .shot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(image) = image else { return };
        let saved = save(&file, &image).map_err(|e| format!("{}: {e}", file.display()));
        let seen = Seen {
            image: &image,
            app,
            theme: theme::of(ctx),
            scale: ctx.pixels_per_point(),
        };
        let checked = saved.and_then(|()| {
            if self.check {
                seen.check(&name)
            } else {
                Ok(())
            }
        });
        if let Err(e) = checked {
            finish(Err(format!("{name}: {e}")));
        }
        if self.check && name == "edited-table" {
            self.acts = (0, 0);
            self.looked_at = true;
            return;
        }
        self.next_screen();
        if self.screens.is_empty() {
            let words = "한글 표본 삼엽충 준랜드마크 볼록 껍질";
            let there = |font: &FontId| ctx.fonts_mut(|f| f.has_glyphs(font, words));
            let fonts = [theme::regular(14.0), theme::strong(14.0)];
            let korean = fonts.iter().all(there);
            // Files that are open cannot be removed on Windows.
            exchange(ctx, app, None);
            finish(korean.then_some(()).ok_or("no Korean glyphs".to_owned()));
        }
    }
}

fn open(app: &mut App, screen: &str, set: Option<usize>) -> Result<(), String> {
    // SCREEN:N shows the specimen N, counted from 0.
    let (screen, specimen) = match screen.split_once(':') {
        Some((screen, n)) => (screen, n.parse().ok()),
        None => (screen, None),
    };
    let (screen, imported) = match screen.strip_prefix("imported-") {
        Some(screen) => (screen, true),
        None => (screen, false),
    };
    let state = &mut app.state;
    let solid = screen.starts_with("3d");
    let wanted = |set: &Set| !set.entries.is_empty() && set.solid() == solid;
    let own = state.imported();
    let place = match set {
        Some(set) => Some(set).filter(|s| *s < state.sets.len()),
        None if imported => state.sets[..own].iter().position(wanted),
        None => state.sets.iter().rposition(wanted),
    };
    let place = place.ok_or("there is no such set")?;
    state.choose_set(place);
    let shown = state.set();
    let example = set.is_none() && !imported;
    let specimen = specimen.or_else(|| match screen {
        "landmarks" if example => Some(2),
        "space" if example => Some(6),
        _ if example => Some(3),
        _ if imported => (shown.entries.iter())
            .position(|e| (e.picture.is_some() || e.model.is_some()) && e.complete()),
        _ => None,
    });
    if let Some(specimen) = specimen {
        state.choose(specimen);
    }
    match screen {
        "3d" if example => state.mark = Some(4),
        // Nothing but the model and its landmarks, which the graphics card draws.
        "3d-perspective" => state.mark = None,
        _ => {}
    }
    state.screen = match screen {
        "library" | "table" | "edited-table" => Screen::Library,
        "space" => Screen::Space,
        _ => Screen::Landmarks,
    };
    app.editor.four = screen != "3d-one";
    app.editor.perspective = screen == "3d-perspective";
    app.editor.wires = !app.editor.perspective;
    app.follow_set();
    app.library.table = ["table", "edited-table"].contains(&screen);
    Ok(())
}

/// Lets the library go that is open and opens the last one of this shelf.
fn exchange(ctx: &Context, app: &mut App, shelf: Option<Shelf>) {
    app.finish();
    app.state.import(Vec::new(), false);
    app.import = Import::new(ctx, shelf, None);
}

/// A library with six specimens that have three landmarks, a curve and a variable.
fn invent(folder: &Path) -> modan3_core::Result<()> {
    let mut library = Library::create(folder)?;
    let set = library.add_dataset(None, "시험 자료", 2)?;
    let marks = ["a", "b", "c"].map(|name| library.add_landmark_def(set, name, ""));
    let curve = library.add_curve_def(set, "가장자리", false, 10)?;
    let place = library.add_variable(set, "산지")?;
    let marks = marks.into_iter().collect::<Result<Vec<_>, _>>()?;
    for i in 0..6 {
        let specimen = library.add_specimen(set, &format!("표본 {}", i + 1))?;
        library.set_value(specimen, place, "태백")?;
        let x = f64::from(i) * 3.0;
        let places = [[10.0 + x, 10.0], [40.0, 50.0 + x], [90.0, 20.0]];
        let values = marks.iter().zip(places);
        let values = values.map(|(m, at)| (*m, Some(LandmarkValue::At(at.to_vec()))));
        library.set_landmarks(specimen, &values.collect::<Vec<_>>())?;
        let trace = Trace {
            points: points(&places),
            anchors: None,
        };
        library.set_trace(specimen, curve, Some(&trace))?;
    }
    Ok(())
}

/// Everything of the chosen set that can be changed.
pub fn contents(app: &App) -> String {
    let set = app.state.set();
    let fields = (0..set.variables.len()).map(Field::Value);
    let fields: Vec<Field> = fields.chain([Field::Name, Field::Note]).collect();
    let entries: Vec<usize> = (0..set.entries.len()).collect();
    let names: Vec<&str> = set.variables.iter().map(|v| v.name.as_str()).collect();
    let table = set.copied(&entries, &fields);
    let shapes = set.entries.iter().map(|e| (&e.landmarks, &e.traces));
    let shapes: Vec<_> = shapes.collect();
    let semi = (0..set.curves.len()).map(|c| app.state.semi(c));
    let semi: Vec<usize> = semi.collect();
    format!("{names:?}\n{table}\n{shapes:?}\n{semi:?}")
}

fn finish(result: Result<(), String>) -> ! {
    clean();
    match result {
        Ok(()) => {
            println!("self-test passed");
            std::process::exit(0)
        }
        Err(e) => {
            println!("self-test FAILED: {e}");
            std::process::exit(1)
        }
    }
}

/// A picture of the window and where things should be in it.
struct Seen<'a> {
    image: &'a ColorImage,
    app: &'a App,
    theme: &'a Theme,
    scale: f32,
}

impl Seen<'_> {
    /// Looks for what only a working screen shows.
    fn check(&self, screen: &str) -> Result<(), String> {
        let red = |c: &Color32| close(*c, theme::LANDMARK_ON_MOUNT, 60);
        let blue = |c: &Color32| close(*c, theme::CURVE_ON_MOUNT, 40);
        // Thin lines are softened at both sides, but darker than anything where this looks.
        let dark = |c: &Color32| c.r().max(c.g()).max(c.b()) < 130;
        let light = |c: &Color32| c.r().min(c.g()).min(c.b()) > 200;
        // Photographs in a test can have a single colour, but not that of the ground.
        let specimen = |c: &Color32| !close(*c, theme::MOUNT, 8);
        match screen {
            "library" => {
                // The sheet is scrolled to the chosen one, so which others are there depends on
                // the size of the window.
                let window = self.image.resolution().map(|v| v as f32 / self.scale);
                let window = Rect::from_min_size(Pos2::ZERO, window.into());
                let whole = |(name, rect): &(&String, &Rect)| {
                    name.starts_with("cell ") && window.contains_rect(**rect)
                };
                let cells: Vec<&String> = self.app.seen.iter().filter(whole).map(|c| c.0).collect();
                self.shades("cell 3", 300)?;
                for cell in cells {
                    self.shades(cell, 300)?;
                    self.count(cell, 1000, "light pixels", |c| c.r() > 150)?;
                }
                self.count("portrait", 100, "red pixels", red)?;
                self.count("portrait", 40, "blue pixels", blue)?;
                // In a low window the facts leave little room for it, or none.
                if window.height() < 768.0 && !self.app.seen.contains_key("bent") {
                    return Ok(());
                }
                self.count("bent", 36, "red pixels", red)?;
                self.count("bent", 20, "blue pixels", blue)
            }
            "table" => {
                self.shades("row 0", 200)?;
                self.shades("name 1", 8)?;
                self.shades("row 3", 200)
            }
            "edited-table" => {
                let set = self.app.state.set();
                let new = set.variables.last().map(|v| v.name.as_str());
                if new != Some(NEW_VARIABLE) || set.text(3, Field::Value(2)) != NEW_VALUE {
                    return Err("what was typed is not in the table".to_owned());
                }
                let heading = format!("heading {}", set.variables.len() - 1);
                self.shades(&heading, 4)?;
                self.shades("value 2 3", 8)?;
                // The next cell is in hand.
                let (well, edge) = (self.theme.well, self.theme.edge);
                self.count("hand", 200, "pixels of its ground", |c| close(*c, well, 4))?;
                self.count("hand", 200, "pixels of its border", |c| close(*c, edge, 4))
            }
            "landmarks" => {
                // One of them is the ring of the landmark that is missing.
                let set = self.app.state.set();
                for i in 0..set.landmarks.len() {
                    self.count(&format!("mark {i}"), 20, "red pixels", red)?;
                }
                for (i, _) in set.curves.iter().enumerate().filter(|c| !c.1.closed) {
                    self.count(&format!("curve {i}"), 10, "blue pixels", blue)?;
                }
                self.count("wire", 6, "dark pixels", dark)?;
                self.numbers(14)?;
                self.shades("canvas", 1000)?;
                self.shades("magnifier", 300)
            }
            "3d" => {
                for i in 0..4 {
                    let view = format!("view {i}");
                    self.shades(&view, 400)?;
                    let whole = self.pixels(&view)?.count();
                    self.count(&view, whole / 50, "light pixels", |c| c.r() > 150)?;
                    self.count(&view, 200, "red pixels", red)?;
                }
                self.count("wire", 6, "dark pixels", dark)?;
                self.numbers(1)
            }
            "3d-perspective" => self.projection(),
            "saved" => {
                self.shades("saving", 8)?;
                // The second one has gone out of sight.
                self.count("mark 0", 12, "red pixels", red)
            }
            "saved-again" => {
                self.shades("heading 1", 4)?;
                self.shades("value 0 3", 8)
            }
            "imported-library" => {
                self.shades("set 0", 8)?;
                let cell = format!("cell {}", self.app.state.selected());
                for place in [cell.as_str(), "portrait"] {
                    self.count(place, 1000, "pixels of a specimen", specimen)?;
                }
                self.count("portrait", 40, "red pixels", red)
            }
            "imported-landmarks" => {
                self.count("canvas", 5000, "pixels of a specimen", specimen)?;
                let marks = &self.app.state.item().landmarks;
                let placed = (0..marks.len()).filter(|m| marks[*m].at().is_some());
                for i in placed.take(5) {
                    self.count(&format!("mark {i}"), 12, "red pixels", red)?;
                }
                self.shades("row 0", 8)
            }
            "imported-3d" => {
                for i in 0..4 {
                    let view = format!("view {i}");
                    self.count(&view, 1000, "pixels of a specimen", specimen)?;
                    self.count(&view, 40, "red pixels", red)?;
                }
                Ok(())
            }
            "imported-space" if self.app.state.set().study.is_err() => {
                // The reason stands in the middle.
                self.count("no space", 40, "pixels like text", |c| {
                    close(*c, self.theme.text, 40)
                })
            }
            "imported-space" => {
                self.shades("points", 20)?;
                self.count("shape", 100, "red pixels", red)?;
                for axis in ["axis 0", "axis 1"] {
                    self.count(axis, 200, "pixels like text", |c| {
                        close(*c, self.theme.text, 40)
                    })?;
                }
                Ok(())
            }
            _ => {
                let theme = self.theme;
                for color in &theme.groups[..3] {
                    let what = "pixels of a group";
                    self.count("points", 200, what, |c| close(*c, *color, 12))?;
                }
                let border = theme.sheet.lerp_to_gamma(theme.groups[0], 0.8);
                self.count("border", 4, "pixels of it", |c| close(*c, border, 60))?;
                for axis in ["axis 0", "axis 1"] {
                    self.count(axis, 200, "blue pixels", |c| close(*c, theme.curve, 40))?;
                    self.count(axis, 400, "pixels like text", |c| close(*c, theme.text, 40))?;
                }
                self.count("shape", 200, "red pixels", red)?;
                self.count("shape", 200, "blue pixels", blue)?;
                self.count("shape", 500, "dark pixels", |c| c.r() < 60)?;
                self.count("shape", 200, "white pixels", light)?;
                self.shades("shape", 1000)
            }
        }
    }

    /// The graphics card draws the model and its landmarks, but where the pointer meets them is
    /// calculated without it. In every view both must agree.
    fn projection(&self) -> Result<(), String> {
        let app = self.app;
        let entry = app.state.item();
        let model = entry.model.as_ref().ok_or("there is no model")?;
        let mesh = model.mesh()?;
        let ball = crate::pictures::checked(&mesh)?;
        let place = |name: &str| app.seen.get(name).ok_or(format!("{name} is missing"));
        let canvas = place("view 0")?.union(*place("view 3")?);
        let (mut whole, mut moved) = (0, 0);
        for (v, (rect, side)) in app.views(canvas).into_iter().enumerate() {
            let camera = app.camera(v, side, ball);
            let flat = Camera {
                eye: None,
                ..camera
            };
            let on = |camera: &Camera, at| rect.min + camera.project(ball.to_unit(at), rect.size());

            let corners = mesh.triangles().iter().flatten();
            let corners = corners.map(|i| on(&camera, mesh.vertices()[*i as usize]));
            let marks: Vec<[f64; 3]> = entry.landmarks.iter().filter_map(|m| m.at()).collect();
            let dots: Vec<Pos2> = marks.iter().map(|at| on(&camera, *at)).collect();
            // A landmark at the edge of the model reaches beyond it.
            let reach = DOT_OF_FOUR + 1.25;
            let around = dots
                .iter()
                .map(|at| Rect::from_center_size(*at, Vec2::splat(2.0 * reach)));
            let expected =
                around.fold(Rect::from_points(&corners.collect::<Vec<_>>()), Rect::union);
            // At the edge of a view a pixel can be mixed with the line beside it.
            let within = rect.shrink(1.0);
            let found = self.bounds(within, |c| !close(*c, theme::MOUNT, 8));
            let found = found.ok_or_else(|| format!("view {v} is empty"))?;
            let expected = expected.intersect(within);
            let off = (found.min - expected.min)
                .abs()
                .max((found.max - expected.max).abs());
            println!("view {v}: the model is {off:?} beside its place");
            if off.max_elem() > 1.5 {
                return Err(format!("the model fills {found:?}, not {expected:?}"));
            }

            for (k, at) in dots.iter().enumerate() {
                let place = Rect::from_center_size(*at, Vec2::splat(3.0 * reach));
                // Another one that reaches into it would be taken for a part of this one.
                let mut others = dots.iter().enumerate().filter(|(j, _)| *j != k);
                if others.any(|(_, o)| place.expand(reach).contains(*o)) {
                    continue;
                }
                let Some(red) = self.bounds(place, |c| close(*c, theme::LANDMARK_ON_MOUNT, 60))
                else {
                    continue;
                };
                // One that the model hides, if only in part, says nothing: the middle of what is
                // left of it lies elsewhere. The soft edge of a whole one takes less than this.
                if red.size().min_elem() < 2.0 * DOT_OF_FOUR - 0.75 {
                    continue;
                }
                whole += 1;
                let off = red.center().distance(*at);
                if off > 1.0 || red.size().max_elem() > 2.0 * DOT_OF_FOUR + 1.5 {
                    return Err(format!("landmark {k} is at {red:?}, not at {at:?}"));
                }
                moved += usize::from(on(&flat, marks[k]).distance(*at) > 5.0);
            }
        }
        // In a small view from the side, few or none of them are whole.
        report("all views", whole, 16, "landmarks in their places")?;
        let what = "landmarks elsewhere than without perspective";
        report("all views", moved, 4, what)
    }

    /// Around all pixels like this in a part of the window, in points.
    fn bounds(&self, part: Rect, wanted: impl Fn(&Color32) -> bool) -> Option<Rect> {
        let mut found = Rect::NOTHING;
        for y in self.range(part.y_range(), 1) {
            for x in self.range(part.x_range(), 0) {
                if wanted(&self.image[(x, y)]) {
                    let min = Pos2::new(x as f32, y as f32) / self.scale;
                    found = found.union(Rect::from_min_size(min, Vec2::splat(1.0 / self.scale)));
                }
            }
        }
        found.is_positive().then_some(found)
    }

    /// The pixels along one side of the window that lie between two points of it.
    fn range(&self, points: Rangef, side: usize) -> std::ops::Range<usize> {
        let most = self.image.resolution()[side];
        let pixel = |v: f32| ((v * self.scale).max(0.0) as usize).min(most);
        pixel(points.min)..pixel(points.max)
    }

    /// Numbers beside the landmarks are white with a dark rim. One may be left out where it would
    /// cover another landmark.
    fn numbers(&self, needed: usize) -> Result<(), String> {
        let seen = &self.app.seen;
        let there: Vec<String> = (0..self.app.state.item().landmarks.len())
            .map(|m| format!("number {m}"))
            .filter(|n| seen.contains_key(n))
            .collect();
        report("landmarks", there.len(), needed, "numbers")?;
        for place in there {
            let dark = |c: &Color32| c.r() < 60;
            self.count(&place, 12, "dark pixels", dark)?;
            self.count(&place, 6, "white pixels", |c| c.r() > 225)?;
        }
        Ok(())
    }

    fn pixels(&self, place: &str) -> Result<impl Iterator<Item = &Color32>, String> {
        let rect: &Rect = self
            .app
            .seen
            .get(place)
            .ok_or_else(|| format!("{place} is not on the screen"))?;
        let w = self.image.width();
        let across = self.range(rect.x_range(), 0);
        let row = move |y: usize| &self.image.pixels()[y * w + across.start..y * w + across.end];
        Ok(self.range(rect.y_range(), 1).flat_map(row))
    }

    fn shades(&self, place: &str, needed: usize) -> Result<(), String> {
        let found = self.pixels(place)?.collect::<HashSet<_>>().len();
        report(place, found, needed, "colours")
    }

    fn count(
        &self,
        place: &str,
        needed: usize,
        what: &str,
        wanted: impl Fn(&Color32) -> bool,
    ) -> Result<(), String> {
        let found = self.pixels(place)?.filter(|c| wanted(c)).count();
        report(place, found, needed, what)
    }
}

fn close(a: Color32, b: Color32, most: u8) -> bool {
    (0..3).all(|k| a[k].abs_diff(b[k]) <= most)
}

fn report(place: &str, found: usize, needed: usize, what: &str) -> Result<(), String> {
    println!("{place}: {found} {what}, at least {needed} needed");
    if found < needed {
        return Err(format!("only {found} {what} at {place}"));
    }
    Ok(())
}

fn save(path: &Path, image: &ColorImage) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(out, "P6 {} {} 255", image.width(), image.height())?;
    for p in image.pixels() {
        out.write_all(&[p.r(), p.g(), p.b()])?;
    }
    out.flush()
}
