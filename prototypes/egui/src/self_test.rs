//! `--self-test DIR`: shows each tab once, saves what was drawn to DIR and exits with 0 only
//! if everything was there. The release workflow runs it on the packaged programs.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use eframe::egui;

/// Frames to let a tab settle before looking at it.
const SETTLE: u32 = 10;

type Shot = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

pub struct SelfTest {
    dir: PathBuf,
    frame: u32,
    shot: Shot,
}

impl SelfTest {
    pub fn new(dir: PathBuf) -> Self {
        // A window that never gets a frame would otherwise wait for ever.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(90));
            finish(Err("no result after 90 s".to_owned()));
        });
        Self {
            dir,
            frame: 0,
            shot: Shot::default(),
        }
    }

    /// Call once per frame; moves `tab` on when the current one has been checked.
    pub fn step(&mut self, ctx: &egui::Context, tab: &mut usize, tabs: usize) {
        ctx.request_repaint();
        self.frame += 1;
        if self.frame == SETTLE {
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
        if let Err(e) = save(&self.dir.join(format!("egui-{tab}.ppm")), &image)
            .map_err(|e| e.to_string())
            .and_then(|()| check(&image, *tab))
        {
            finish(Err(format!("tab {tab}: {e}")));
        }
        println!("tab {tab}: ok, {}x{}", image.width(), image.height());
        self.frame = 0;
        *tab += 1;
        if *tab == tabs {
            let korean = ctx.fonts_mut(|f| {
                f.has_glyphs(
                    &egui::FontId::proportional(14.0),
                    "한글 표본 삼엽충 준랜드마크",
                )
            });
            finish(korean.then_some(()).ok_or("no Korean glyphs".to_owned()));
        }
    }
}

fn finish(result: Result<(), String>) -> ! {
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

/// The 3D tab must have a shaded surface in each quarter of the window; the others must
/// show more than a flat background.
fn check(image: &egui::ColorImage, tab: usize) -> Result<(), String> {
    let [w, h] = image.resolution();
    let colors = |x0: usize, y0: usize, across: usize, down: usize| {
        (y0..y0 + down)
            .flat_map(|y| (x0..x0 + across).map(move |x| image.pixels()[y * w + x]))
            .collect::<HashSet<_>>()
            .len()
    };
    if tab != 1 {
        let n = colors(0, 0, w, h);
        return if n > 8 {
            Ok(())
        } else {
            Err(format!("only {n} colours"))
        };
    }
    // Stay clear of the text at the top.
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let n = colors(x * w / 2 + w / 8, y * h / 2 + h / 6, w / 4, h / 4);
        if n < 30 {
            return Err(format!("view {x},{y} has only {n} colours"));
        }
    }
    Ok(())
}

fn save(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(out, "P6 {} {} 255", image.width(), image.height())?;
    for p in image.pixels() {
        out.write_all(&[p.r(), p.g(), p.b()])?;
    }
    out.flush()
}
