//! Photographs and models take up to a second to make, so threads make them and the screens
//! show a quiet grey until they are there.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use glam::Vec3;
use modan3_core::mesh::Mesh;
use modan3_demo::{Form, PICTURE};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Want {
    /// Cut to the animal, for the contact sheet.
    Thumb(usize),
    Photo(usize),
    /// Without the rock.
    Cutout(usize),
    Solid(usize),
    /// The file given at the start.
    Opened,
}

enum Made {
    /// The largest first, each half as large as the one before: textures have no mip maps.
    Picture(Vec<TextureHandle>),
    Solid(Arc<Solid>),
}

/// A model scaled to the unit sphere, with what its shading needs.
pub struct Solid {
    pub mesh: Mesh,
    pub normals: Vec<Vec3>,
    /// For each vertex, how much darker hollows are and how much lighter ridges.
    pub relief: Vec<f32>,
    pub centre: [f64; 3],
    pub radius: f64,
}

/// Centre and radius of what is seen of a model: a vertex that no face uses says nothing about
/// it. `None` if there is nothing to see, or if it is too large to be calculated with.
pub fn extent(mesh: &Mesh) -> Option<([f64; 3], f64)> {
    let corners = || {
        let used = mesh.triangles().iter().flatten();
        used.map(|i| mesh.vertices()[*i as usize])
    };
    let limit =
        |k: usize, start: f64, pick: fn(f64, f64) -> f64| corners().map(|v| v[k]).fold(start, pick);
    let centre = [0, 1, 2].map(|k| {
        let low = limit(k, f64::INFINITY, f64::min);
        0.5 * low + 0.5 * limit(k, f64::NEG_INFINITY, f64::max)
    });
    let far = |v: [f64; 3]| {
        let squares = [0, 1, 2].map(|k| (v[k] - centre[k]).powi(2));
        squares.iter().sum::<f64>()
    };
    let radius = corners().map(far).fold(0.0, f64::max).sqrt();
    radius.is_normal().then_some((centre, radius))
}

impl Solid {
    pub fn new(mesh: &Mesh) -> Option<Self> {
        let (centre, radius) = extent(mesh)?;
        let vertices = mesh.vertices().iter();
        let unit = vertices.map(|v| [0, 1, 2].map(|k| (v[k] - centre[k]) / radius));
        let mesh = Mesh::new(unit.collect(), mesh.triangles().to_vec()).ok()?;
        let normals = mesh.normals().iter().map(|n| vec3(*n)).collect::<Vec<_>>();
        let relief = relief(&mesh, &normals);
        Some(Self {
            mesh,
            normals,
            relief,
            centre,
            radius,
        })
    }

    pub fn to_unit(&self, at: [f64; 3]) -> Vec3 {
        vec3([0, 1, 2].map(|k| (at[k] - self.centre[k]) / self.radius))
    }

    pub fn to_model(&self, at: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| at[k] * self.radius + self.centre[k])
    }

    /// Enough decimals to tell places apart that lie a thousandth of the model from each other.
    pub fn decimals(&self) -> usize {
        crate::widgets::decimals(self.radius / 1000.0)
    }

    /// The direction the surface faces nearest to a point.
    pub fn normal_at(&self, at: Vec3) -> Vec3 {
        let gap = |i: usize| (vec3(self.mesh.vertices()[i]) - at).length_squared();
        (0..self.normals.len())
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
            .map_or(Vec3::Z, |i| self.normals[i])
    }
}

fn vec3(v: [f64; 3]) -> Vec3 {
    Vec3::from_array(v.map(|c| c as f32))
}

/// How far each vertex stands out of the surface after that has been smoothed.
fn relief(mesh: &Mesh, normals: &[Vec3]) -> Vec<f32> {
    let start: Vec<Vec3> = mesh.vertices().iter().map(|v| vec3(*v)).collect();
    let mut smooth = start.clone();
    for _ in 0..40 {
        let mut sums = vec![(Vec3::ZERO, 0.0_f32); smooth.len()];
        for t in mesh.triangles() {
            let [a, b, c] = t.map(|i| i as usize);
            for (at, one, other) in [(a, b, c), (b, c, a), (c, a, b)] {
                sums[at].0 += smooth[one] + smooth[other];
                sums[at].1 += 2.0;
            }
        }
        for (at, (sum, count)) in smooth.iter_mut().zip(&sums) {
            if *count > 0.0 {
                *at = 0.5 * *at + 0.5 * *sum / *count;
            }
        }
    }
    let height = |i: usize| (start[i] - smooth[i]).dot(normals[i]);
    (0..start.len())
        .map(|i| (1.0 + 11.0 * height(i)).clamp(0.4, 1.25))
        .collect()
}

struct Queue {
    /// The next one is at the end.
    jobs: Mutex<Vec<Want>>,
    more: Condvar,
}

pub struct Pictures {
    queue: Arc<Queue>,
    /// `None` while it is being made.
    made: HashMap<Want, Option<Made>>,
    finished: Receiver<(Want, Option<Made>)>,
    /// Whole photographs, the latest at the end; older ones are given up.
    recent: Vec<Want>,
}

struct Workshop {
    ctx: Context,
    forms: Vec<Form>,
    opened: Option<Mesh>,
}

/// Whole photographs kept in memory, about 5 MB each.
const KEPT: usize = 12;

impl Pictures {
    pub fn new(ctx: &Context, forms: Vec<Form>, opened: Option<Mesh>) -> Self {
        let queue = Arc::new(Queue {
            jobs: Mutex::default(),
            more: Condvar::new(),
        });
        let workshop = Arc::new(Workshop {
            ctx: ctx.clone(),
            forms,
            opened,
        });
        let (sender, finished) = channel();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() - 1);
        for _ in 0..threads.clamp(1, 4) {
            let (queue, workshop, sender) = (queue.clone(), workshop.clone(), sender.clone());
            std::thread::spawn(move || work(&queue, &workshop, &sender));
        }
        Self {
            queue,
            made: HashMap::new(),
            finished,
            recent: Vec::new(),
        }
    }

    /// Takes over what the threads have finished. Call once per frame.
    pub fn collect(&mut self) {
        for (want, made) in self.finished.try_iter() {
            match made {
                Some(made) => self.made.insert(want, Some(made)),
                None => None,
            };
        }
    }

    /// The smallest picture that has at least `pixels` across, or `None` until it is made.
    pub fn picture(&mut self, want: Want, pixels: f32) -> Option<TextureId> {
        self.ask(want);
        match self.made.get(&want)? {
            Some(Made::Picture(levels)) => levels
                .iter()
                .rev()
                .find(|l| l.resolution()[0] as f32 >= 0.95 * pixels)
                .or(levels.first())
                .map(TextureHandle::id),
            _ => None,
        }
    }

    pub fn solid(&mut self, want: Want) -> Option<Arc<Solid>> {
        self.ask(want);
        match self.made.get(&want)? {
            Some(Made::Solid(solid)) => Some(solid.clone()),
            _ => None,
        }
    }

    /// How many are still being made.
    pub fn waiting(&self) -> usize {
        self.made.values().filter(|m| m.is_none()).count()
    }

    fn ask(&mut self, want: Want) {
        let whole = matches!(want, Want::Photo(_));
        if whole && self.recent.last() != Some(&want) {
            self.recent.retain(|w| *w != want);
            self.recent.push(want);
            if self.recent.len() > KEPT {
                let old = self.recent.remove(0);
                self.made.remove(&old);
            }
        }
        if self.made.contains_key(&want) {
            return;
        }
        let mut jobs = self
            .queue
            .jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if whole {
            // Someone is leafing through the specimens: only the last one matters.
            jobs.retain(|j| {
                let keep = !matches!(j, Want::Photo(_));
                if !keep {
                    self.made.remove(j);
                }
                keep
            });
        }
        if matches!(want, Want::Thumb(_)) {
            jobs.insert(0, want);
        } else {
            jobs.push(want);
        }
        self.made.insert(want, None);
        self.queue.more.notify_one();
    }
}

fn work(queue: &Queue, workshop: &Workshop, sender: &Sender<(Want, Option<Made>)>) {
    loop {
        let mut jobs = queue.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        let want = loop {
            if let Some(want) = jobs.pop() {
                break want;
            }
            jobs = queue
                .more
                .wait(jobs)
                .unwrap_or_else(PoisonError::into_inner);
        };
        drop(jobs);
        if sender.send((want, workshop.make(want))).is_err() {
            return;
        }
        workshop.ctx.request_repaint();
    }
}

impl Workshop {
    fn make(&self, want: Want) -> Option<Made> {
        let solid = |mesh: &Mesh| Some(Made::Solid(Arc::new(Solid::new(mesh)?)));
        match want {
            Want::Thumb(i) => {
                let form = &self.forms[i];
                // Sharp also where a point has two pixels.
                let size = [288, 352];
                let k = size[0] as f64 / frame(form)[0];
                Some(self.picture(want, size, form.scaled(k).picture(size)))
            }
            Want::Photo(i) => Some(self.picture(want, PICTURE, self.forms[i].picture(PICTURE))),
            Want::Cutout(i) => {
                let size = PICTURE.map(|v| v * 2 / 3);
                let form = self.forms[i].scaled(2.0 / 3.0);
                Some(self.picture(want, size, form.cutout(size)))
            }
            Want::Solid(i) => solid(&self.forms[i].mesh(320)),
            Want::Opened => solid(self.opened.as_ref()?),
        }
    }

    fn picture(&self, want: Want, size: [usize; 2], rgba: Vec<u8>) -> Made {
        let mut image = ColorImage::from_rgba_unmultiplied(size, &rgba);
        let mut levels = Vec::new();
        loop {
            let half = (image.width() > 60).then(|| halved(&image));
            let name = format!("{want:?} {}", image.width());
            levels.push(self.ctx.load_texture(name, image, TextureOptions::LINEAR));
            match half {
                Some(half) => image = half,
                None => return Made::Picture(levels),
            }
        }
    }
}

/// Width and height of the part of a photograph around the animal, with the same middle and
/// proportions as the whole.
pub fn frame(form: &Form) -> [f64; 2] {
    let middle = PICTURE.map(|v| v as f64 / 2.0);
    let mut all = form.landmarks(PICTURE);
    all.extend(form.outline(PICTURE));
    let reach = |k: usize| {
        let gaps = all.iter().map(|p| (p[k] - middle[k]).abs());
        gaps.fold(0.0, f64::max) / middle[k]
    };
    let share = 1.13 * reach(0).max(reach(1));
    PICTURE.map(|v| v as f64 * share)
}

fn halved(image: &ColorImage) -> ColorImage {
    let [w, h] = image.resolution();
    let size = [w / 2, h / 2];
    let pixels = (0..size[0] * size[1]).map(|k| {
        let (x, y) = (2 * (k % size[0]), 2 * (k / size[0]));
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| image[(x + i, y + j)]);
        let mean = |c: usize| (four.iter().map(|p| u32::from(p[c])).sum::<u32>() / 4) as u8;
        Color32::from_rgba_premultiplied(mean(0), mean(1), mean(2), mean(3))
    });
    ColorImage::new(size, pixels.collect())
}
