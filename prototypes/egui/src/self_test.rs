//! `--self-test DIR`: goes through the screens, saves what was drawn to DIR and exits with 0
//! only if everything was there. The release workflow runs it on the packaged programs.
//! `--shot FILE` saves a single screen. With a library both first import it into a folder of their
//! own, and the self-test looks at it too.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use eframe::egui::{Color32, ColorImage, Context, FontId, Pos2, Rect};

use crate::App;
use modan3_study::Set;

use crate::state::{Marks as _, Screen};
use crate::theme::{self, Theme};

/// Frames without anything still being made before a screen is looked at.
const SETTLE: u32 = 6;

type Shot = Arc<Mutex<Option<Arc<ColorImage>>>>;

pub struct Job {
    /// Name and file of each screen still to come, the next one at the end.
    screens: Vec<(String, PathBuf)>,
    check: bool,
    /// The set to look at, unless the screen has its own.
    set: Option<usize>,
    calm: u32,
    shot: Shot,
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
        let mut names = vec!["library", "table", "landmarks", "3d", "space"];
        if library {
            names.extend([
                "imported-library",
                "imported-landmarks",
                "imported-space",
                "imported-3d",
            ]);
        }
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
            std::thread::sleep(Duration::from_secs(90));
            finish(Err("no result after 90 s".to_owned()));
        });
        Self {
            screens,
            check,
            set,
            calm: 0,
            shot: Shot::default(),
        }
    }

    /// Call once per frame, after it has been drawn.
    pub fn step(&mut self, ctx: &Context, app: &mut App) {
        ctx.request_repaint();
        let Some((name, file)) = self.screens.last() else {
            return;
        };
        if app.import.running() {
            return;
        }
        if let Some(why) = app.import.problem() {
            finish(Err(why.to_owned()));
        }
        if self.calm == 0
            && let Err(e) = open(app, name, self.set)
        {
            finish(Err(format!("{name}: {e}")));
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
        let saved = save(file, &image).map_err(|e| format!("{}: {e}", file.display()));
        let seen = Seen {
            image: &image,
            app,
            theme: theme::of(ctx),
            scale: ctx.pixels_per_point(),
        };
        let checked = saved.and_then(|()| if self.check { seen.check(name) } else { Ok(()) });
        if let Err(e) = checked {
            finish(Err(format!("{name}: {e}")));
        }
        self.calm = 0;
        self.screens.pop();
        if self.screens.is_empty() {
            let words = "한글 표본 삼엽충 준랜드마크 볼록 껍질";
            let there = |font: &FontId| ctx.fonts_mut(|f| f.has_glyphs(font, words));
            let fonts = [theme::regular(14.0), theme::strong(14.0)];
            let korean = fonts.iter().all(there);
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
    if screen == "3d" && example {
        state.mark = Some(4);
    }
    state.screen = match screen {
        "library" | "table" => Screen::Library,
        "space" => Screen::Space,
        _ => Screen::Landmarks,
    };
    app.editor.four = screen != "3d-one";
    app.follow_set();
    app.library.table = screen == "table";
    Ok(())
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
                for place in ["portrait", "bent"] {
                    self.count(place, 100, "red pixels", red)?;
                    self.count(place, 40, "blue pixels", blue)?;
                }
                Ok(())
            }
            "table" => {
                self.shades("row 0", 200)?;
                self.shades("name 1", 8)?;
                self.shades("row 3", 200)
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
        let [w, h] = self.image.resolution();
        let clamp = |v: f32, most: usize| ((v * self.scale).max(0.0) as usize).min(most);
        let (left, right) = (clamp(rect.left(), w), clamp(rect.right(), w));
        let (top, bottom) = (clamp(rect.top(), h), clamp(rect.bottom(), h));
        let row = move |y: usize| &self.image.pixels()[y * w + left..y * w + right];
        Ok((top..bottom).flat_map(row))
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
