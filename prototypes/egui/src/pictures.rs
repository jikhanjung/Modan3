//! Photographs and models take up to seconds to read, so threads read them and the screens show
//! a quiet grey until they are there. In every frame the screens ask for what they show; what
//! nobody asks for any more is not begun.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use eframe::egui::{Color32, ColorImage, Context, Event, TextureHandle, TextureId, TextureOptions};
use glam::Vec3;
use modan3_core::mesh::Mesh;
use modan3_study::{Entry, Model, Picture, Region, Set, eye_distance, fitted};

/// In the order in which they are made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// All of a picture.
    Whole,
    Solid,
    /// Around the specimen and without its surroundings if they are known, to be bent.
    Cutout,
    /// The part between two corners as large as it is in the file.
    Detail([i32; 4]),
    /// Around the specimen, for the contact sheet.
    Thumb,
}

/// Something of one specimen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Want {
    pub kind: Kind,
    /// [`Set::id`]
    pub set: u64,
    pub item: usize,
}

/// What became of a wish.
pub enum Loaded<T> {
    Ready(T),
    Waiting,
    /// There is no file, or it cannot be read.
    Nothing,
}

impl<T> Loaded<T> {
    pub fn ready(self) -> Option<T> {
        match self {
            Self::Ready(t) => Some(t),
            _ => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Loaded<U> {
        match self {
            Self::Ready(t) => Loaded::Ready(f(t)),
            Self::Waiting => Loaded::Waiting,
            Self::Nothing => Loaded::Nothing,
        }
    }
}

/// A picture on the graphics card and the part of the original that it shows.
#[derive(Clone, Copy)]
pub struct Shown {
    pub texture: TextureId,
    pub region: Region,
}

enum Made {
    /// The largest first, each half as large as the one before: textures have no mip maps.
    Picture(Vec<TextureHandle>, Region),
    Solid(Arc<Solid>),
    /// Why not, for the user.
    Failed(String),
}

/// Where a model lies: in the unit sphere it is easy to turn and to shade.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub centre: [f64; 3],
    pub radius: f64,
    /// How many radii the eye is away from the centre in perspective.
    pub eye: f64,
}

/// A model scaled to the unit sphere, with what its shading needs.
pub struct Solid {
    pub mesh: Mesh,
    pub normals: Vec<Vec3>,
    /// For each vertex, how much darker hollows are and how much lighter ridges.
    pub relief: Vec<f32>,
    pub ball: Ball,
}

impl Ball {
    pub fn to_unit(self, at: [f64; 3]) -> Vec3 {
        vec3([0, 1, 2].map(|k| (at[k] - self.centre[k]) / self.radius))
    }

    pub fn to_model(self, at: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| at[k] * self.radius + self.centre[k])
    }

    /// Enough decimals to tell places apart that lie a thousandth of the model from each other.
    pub fn decimals(&self) -> usize {
        crate::widgets::decimals(self.radius / 1000.0)
    }

    /// Around what is seen of a model: a vertex that no face uses says nothing about it. `None`
    /// if there is nothing to see, or if it is too large to be calculated with.
    fn around(mesh: &Mesh) -> Option<Self> {
        let corners = || {
            let used = mesh.triangles().iter().flatten();
            used.map(|i| mesh.vertices()[*i as usize])
        };
        let limit = |k: usize, start: f64, pick: fn(f64, f64) -> f64| {
            corners().map(|v| v[k]).fold(start, pick)
        };
        let ends = [0, 1, 2].map(|k| {
            let low = limit(k, f64::INFINITY, f64::min);
            [low, limit(k, f64::NEG_INFINITY, f64::max)]
        });
        let centre = ends.map(|[low, high]| 0.5 * low + 0.5 * high);
        let far = |v: [f64; 3]| {
            let squares = [0, 1, 2].map(|k| (v[k] - centre[k]).powi(2));
            squares.iter().sum::<f64>()
        };
        let radius = corners().map(far).fold(0.0, f64::max).sqrt();
        radius.is_normal().then(|| Self {
            centre,
            radius,
            eye: eye_distance(ends.map(|[low, high]| high - low), radius),
        })
    }
}

impl Solid {
    /// An error is for the user.
    pub fn new(mesh: &Mesh) -> Result<Self, String> {
        let ball = checked(mesh)?;
        let vertices = mesh.vertices().iter();
        let unit = vertices.map(|v| [0, 1, 2].map(|k| (v[k] - ball.centre[k]) / ball.radius));
        let mesh = Mesh::new(unit.collect(), mesh.triangles().to_vec())
            .map_err(|e| format!("3D 모델로 쓸 수 없습니다. ({e})"))?;
        let normals = mesh.normals().iter().map(|n| vec3(*n)).collect::<Vec<_>>();
        let relief = relief(&mesh, &normals);
        Ok(Self {
            mesh,
            normals,
            relief,
            ball,
        })
    }

    /// The direction the surface faces nearest to a point.
    pub fn normal_at(&self, at: Vec3) -> Vec3 {
        let gap = |i: usize| (vec3(self.mesh.vertices()[i]) - at).length_squared();
        (0..self.normals.len())
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
            .map_or(Vec3::Z, |i| self.normals[i])
    }
}

/// Where a model lies, or for the user why it cannot be shown.
pub fn checked(mesh: &Mesh) -> Result<Ball, String> {
    if !crate::scene::fits(mesh) {
        return Err("이 시제품이 다룰 수 있는 크기를 넘습니다.".to_owned());
    }
    Ball::around(mesh).ok_or_else(|| "모델의 크기가 0이거나 계산할 수 없을 만큼 큽니다.".to_owned())
}

/// The part of a picture that shows a specimen in a frame of this height for its width. It has
/// some room around it, but rather less of it than empty ground beside the picture.
pub fn framed(entry: &Entry, picture: &Picture, margin: f64, tall: f64) -> Region {
    let edge = picture.size.map(|v| v as f64);
    let whole = [[0.0; 2], edge];
    let parts = [1.0, 0.7, 0.4].map(|share| {
        let region = entry.region(share * margin).unwrap_or(whole);
        fitted(region, tall, Some(whole))
    });
    let filled = |[low, high]: &Region| (0..2).all(|k| low[k] >= 0.0 && high[k] <= edge[k]);
    parts.into_iter().find(filled).unwrap_or(parts[0])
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

/// What a thread needs to fulfil a wish.
#[derive(Clone)]
enum Task {
    /// Not longer than this on any side.
    Whole(Picture, usize),
    Part {
        picture: Picture,
        region: Region,
        size: [usize; 2],
        cut: bool,
    },
    Solid(Model),
}

struct Wish {
    want: Want,
    /// When it was asked for first without a break.
    since: u64,
    task: Task,
}

#[derive(Default)]
struct Queue {
    /// The next one is at the end.
    jobs: Vec<(Want, Task)>,
    /// Being made, or made and not taken over yet.
    busy: HashSet<Want>,
    /// Nobody will ask for anything any more.
    closed: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

pub struct Pictures {
    ctx: Context,
    /// Those that there are, by [`Set::id`].
    sets: HashSet<u64>,
    shared: Shared,
    finished: Receiver<(Want, Made)>,
    /// With the frame in which each was needed last.
    made: HashMap<Want, (Made, u64)>,
    /// What failed and is tried once more. The disk may only have been away for a moment.
    doubted: HashSet<Want>,
    /// What this frame needs and does not have.
    wishes: Vec<Wish>,
    /// Since when the last frame wanted what it did not have.
    before: HashMap<Want, u64>,
    frame: u64,
    /// The longest side of a texture.
    limit: usize,
}

/// Width of a thumbnail: sharp also where a point has two pixels.
const THUMB: usize = 288;
/// Its height for its width.
pub const THUMB_TALL: f64 = 1.12;
/// Side of the whole picture in memory. Of larger ones the part that is looked at comes on top.
const WHOLE: usize = 4096;

/// What is kept for later: thumbnails and models by number, larger pictures by bytes.
const THUMBS: usize = 500;
const SOLIDS: usize = 3;
const BYTES: usize = 300 << 20;

impl Pictures {
    pub fn new(ctx: &Context, sets: HashSet<u64>) -> Self {
        let (sender, finished) = channel();
        let pictures = Self::without_threads(ctx, sets, finished);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() - 1);
        for _ in 0..threads.clamp(1, 4) {
            let (ctx, shared) = (ctx.clone(), pictures.shared.clone());
            let sender = sender.clone();
            std::thread::spawn(move || work(&ctx, &shared, &sender));
        }
        pictures
    }

    /// Nothing is ever made.
    #[cfg(test)]
    pub fn idle(ctx: &Context, sets: HashSet<u64>) -> Self {
        Self::without_threads(ctx, sets, channel().1)
    }

    fn without_threads(
        ctx: &Context,
        sets: HashSet<u64>,
        finished: Receiver<(Want, Made)>,
    ) -> Self {
        Self {
            ctx: ctx.clone(),
            sets,
            shared: Shared::default(),
            finished,
            made: HashMap::new(),
            doubted: HashSet::new(),
            wishes: Vec::new(),
            before: HashMap::new(),
            frame: 0,
            limit: WHOLE,
        }
    }

    /// Takes over what the threads have finished. Call at the beginning of a frame.
    pub fn collect(&mut self) {
        self.frame += 1;
        self.limit = self.ctx.input(|i| i.max_texture_side).min(WHOLE);
        self.wishes.clear();
        let back = |e: &Event| matches!(e, Event::WindowFocused(true));
        if self.ctx.input(|i| i.events.iter().any(back)) {
            // Somebody may have been away to bring back a disk.
            self.try_again();
        }
        for (want, made) in self.finished.try_iter() {
            lock(&self.shared.0).busy.remove(&want);
            self.doubted.remove(&want);
            if !self.sets.contains(&want.set) {
                continue;
            }
            if !made.failed() {
                // Nor is the file away for the others of this specimen.
                let own = |w: &Want| (w.set, w.item) == (want.set, want.item);
                self.made.retain(|w, (m, _)| !(own(w) && m.failed()));
            }
            if let Kind::Detail(_) = want.kind {
                // Only the last one is worth its memory.
                self.made.retain(|w, _| !matches!(w.kind, Kind::Detail(_)));
            }
            self.made.insert(want, (made, self.frame));
        }
    }

    /// What could not be read is tried once more as soon as it is needed. Until it is there
    /// nothing changes on the screen.
    pub fn try_again(&mut self) {
        let failed = self.made.iter().filter(|(_, (made, _))| made.failed());
        self.doubted.extend(failed.map(|(want, _)| want));
    }

    /// Lets the threads work on what this frame asked for and forgets what was not needed for
    /// the longest time. Call at the end of a frame.
    pub fn settle(&mut self) {
        // Taken from the end: the most important kind, of these the newest wishes, of these the
        // one that was drawn first.
        self.wishes.reverse();
        (self.wishes).sort_by_key(|w| (std::cmp::Reverse(w.want.kind), w.since));
        let mut queue = lock(&self.shared.0);
        let open = self.wishes.iter().filter(|w| !queue.busy.contains(&w.want));
        let jobs: Vec<_> = open.map(|w| (w.want, w.task.clone())).collect();
        queue.jobs = jobs;
        if !queue.jobs.is_empty() {
            self.shared.1.notify_all();
        }
        drop(queue);
        self.before = self.wishes.iter().map(|w| (w.want, w.since)).collect();
        self.forget(THUMBS, |w| w.kind == Kind::Thumb, |_| 1);
        self.forget(SOLIDS, |w| w.kind == Kind::Solid, |_| 1);
        let large = |w: &Want| !matches!(w.kind, Kind::Thumb | Kind::Solid);
        self.forget(BYTES, large, Made::bytes);
    }

    /// Drops the oldest of a kind until the rest is not larger than `most`, but nothing that is
    /// on the screen.
    fn forget(&mut self, most: usize, kind: impl Fn(&Want) -> bool, size: impl Fn(&Made) -> usize) {
        let own = self.made.iter().filter(|(w, _)| kind(w));
        let mut all: Vec<(u64, Want, usize)> = own
            .map(|(w, (made, used))| (*used, *w, size(made)))
            .collect();
        let mut total: usize = all.iter().map(|a| a.2).sum();
        if total <= most {
            return;
        }
        all.sort_unstable_by_key(|a| a.0);
        for (used, want, size) in all {
            if total <= most || used >= self.frame {
                return;
            }
            self.made.remove(&want);
            total -= size;
        }
    }

    /// Drops everything of other sets, also what is still being made.
    pub fn keep(&mut self, sets: HashSet<u64>) {
        self.made.retain(|w, _| sets.contains(&w.set));
        self.doubted.retain(|w| sets.contains(&w.set));
        self.sets = sets;
    }

    /// How much the last frame asked for that is not there.
    pub fn waiting(&self) -> usize {
        self.wishes.len()
    }

    /// The models that are in memory.
    pub fn solids(&self) -> impl Iterator<Item = Want> {
        self.made.keys().copied().filter(|w| w.kind == Kind::Solid)
    }

    /// Why the picture or model of a specimen could not be shown, as far as anyone has tried.
    pub fn problem(&self, set: &Set, item: usize) -> Option<String> {
        let failed = |kind| {
            let set = set.id;
            match self.made.get(&Want { kind, set, item }) {
                Some((Made::Failed(why), _)) => Some(why),
                _ => None,
            }
        };
        if let Some(why) = failed(Kind::Solid) {
            return Some(format!("모델을 열지 못했습니다. {why}"));
        }
        let why = failed(Kind::Whole).or(failed(Kind::Thumb))?;
        Some(format!("사진을 열지 못했습니다. {why}"))
    }

    /// The specimen on its picture, at least `pixels` across if there are as many.
    pub fn thumb(&mut self, set: &Set, item: usize, pixels: f32) -> Loaded<Shown> {
        self.picture(Kind::Thumb, set, item, pixels, |entry, picture, _| {
            Task::Part {
                region: framed(entry, &picture, 0.07, THUMB_TALL),
                size: [THUMB, (THUMB as f64 * THUMB_TALL).round() as usize],
                cut: false,
                picture,
            }
        })
    }

    pub fn whole(&mut self, set: &Set, item: usize, pixels: f32) -> Loaded<Shown> {
        self.picture(Kind::Whole, set, item, pixels, |_, picture, limit| {
            Task::Whole(picture, limit)
        })
    }

    /// The part of the picture that can be bent together with the specimen, which was `found`
    /// like this by the analysis.
    pub fn cutout(&mut self, set: &Set, item: usize, found: &Entry, pixels: f32) -> Loaded<Shown> {
        self.picture(Kind::Cutout, set, item, pixels, |_, picture, _| {
            let whole = [[0.0; 2], picture.size.map(|v| v as f64)];
            let region = found.region(0.15).unwrap_or(whole);
            let wide = [0, 1].map(|k| region[1][k] - region[0][k]);
            let factor = (900.0 / wide[0].max(wide[1])).min(1.0);
            Task::Part {
                region,
                size: wide.map(|v| ((v * factor).round() as usize).max(1)),
                cut: picture.can_be_cut(),
                picture,
            }
        })
    }

    /// How much smaller the whole picture is in memory than in the file, if it is.
    pub fn reduced(&self, picture: &Picture) -> Option<f64> {
        let share = self.limit as f64 / picture.size[0].max(picture.size[1]) as f64;
        (share < 1.0).then_some(share)
    }

    /// The last part of a picture that was asked for with [`Pictures::sharpen`].
    pub fn detail(&self, set: &Set, item: usize) -> Option<Shown> {
        let own = |w: &Want| matches!(w.kind, Kind::Detail(_)) && (w.set, w.item) == (set.id, item);
        let (_, (made, _)) = self.made.iter().find(|(w, _)| own(w))?;
        made.shown(f32::INFINITY)
    }

    /// Asks for a part of a picture with all pixels that it has there, or with as many as
    /// `most` if that is less.
    pub fn sharpen(&mut self, set: &Set, item: usize, region: Region, most: [usize; 2]) {
        // Whole pixels, and those at the edges as well.
        let [low, high] = region;
        let [a, b] = low.map(|v| v.floor() as i32);
        let [c, d] = high.map(|v| v.ceil() as i32);
        if c <= a || d <= b {
            return;
        }
        let whole = [[a, b], [c, d]].map(|corner| corner.map(f64::from));
        let wide = [c - a, d - b].map(|v| v as usize);
        let size = [0, 1].map(|k| wide[k].min(most[k]).clamp(1, self.limit));
        self.picture(
            Kind::Detail([a, b, c, d]),
            set,
            item,
            0.0,
            |_, picture, _| Task::Part {
                picture,
                region: whole,
                size,
                cut: false,
            },
        );
    }

    /// The model of a specimen, ready to be drawn.
    pub fn solid(&mut self, set: &Set, item: usize) -> Loaded<Arc<Solid>> {
        let want = Want {
            kind: Kind::Solid,
            set: set.id,
            item,
        };
        let Some(model) = set.entries.get(item).and_then(|e| e.model.as_ref()) else {
            return Loaded::Nothing;
        };
        self.need(want, || Task::Solid(model.clone()));
        match self.made.get(&want) {
            Some((Made::Solid(solid), _)) => Loaded::Ready(solid.clone()),
            Some(_) => Loaded::Nothing,
            None => Loaded::Waiting,
        }
    }

    /// The smallest version with at least `pixels` across.
    fn picture(
        &mut self,
        kind: Kind,
        set: &Set,
        item: usize,
        pixels: f32,
        task: impl FnOnce(&Entry, Picture, usize) -> Task,
    ) -> Loaded<Shown> {
        let want = Want {
            kind,
            set: set.id,
            item,
        };
        let Some((entry, picture)) =
            (set.entries.get(item)).and_then(|e| Some((e, e.picture.clone()?)))
        else {
            return Loaded::Nothing;
        };
        let limit = self.limit;
        self.need(want, || task(entry, picture, limit));
        match self.made.get(&want) {
            Some((made, _)) => made.shown(pixels).map_or(Loaded::Nothing, Loaded::Ready),
            None => Loaded::Waiting,
        }
    }

    fn need(&mut self, want: Want, task: impl FnOnce() -> Task) {
        let mut known = false;
        if let Some((made, used)) = self.made.get_mut(&want) {
            // It has just come into sight.
            if made.failed() && *used + 1 < self.frame {
                self.doubted.insert(want);
            }
            *used = self.frame;
            known = !self.doubted.contains(&want);
        }
        if !known && !self.wishes.iter().any(|w| w.want == want) {
            self.wishes.push(Wish {
                want,
                since: self.before.get(&want).copied().unwrap_or(self.frame),
                task: task(),
            });
        }
    }
}

/// The threads end with the window that they work for.
impl Drop for Pictures {
    fn drop(&mut self) {
        let mut queue = lock(&self.shared.0);
        queue.jobs.clear();
        queue.closed = true;
        self.shared.1.notify_all();
    }
}

impl Made {
    fn failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    fn shown(&self, pixels: f32) -> Option<Shown> {
        let Self::Picture(levels, region) = self else {
            return None;
        };
        let enough = |l: &&TextureHandle| l.resolution()[0] as f32 >= 0.95 * pixels;
        let level = levels.iter().rev().find(enough).or(levels.first())?;
        Some(Shown {
            texture: level.id(),
            region: *region,
        })
    }

    /// On the graphics card.
    fn bytes(&self) -> usize {
        match self {
            Self::Picture(levels, _) => {
                let size = |l: &TextureHandle| 4 * l.resolution()[0] * l.resolution()[1];
                levels.iter().map(size).sum()
            }
            _ => 0,
        }
    }
}

fn lock(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(ctx: &Context, shared: &Shared, sender: &Sender<(Want, Made)>) {
    let (queue, more) = (&shared.0, &shared.1);
    loop {
        let mut waiting = lock(queue);
        let (want, task) = loop {
            if waiting.closed {
                return;
            }
            if let Some(job) = waiting.jobs.pop() {
                waiting.busy.insert(job.0);
                break job;
            }
            waiting = more.wait(waiting).unwrap_or_else(PoisonError::into_inner);
        };
        drop(waiting);
        // A decoder that gives up on a damaged file must not take the thread with it.
        let made = catch_unwind(AssertUnwindSafe(|| make(ctx, want, &task)))
            .unwrap_or_else(|_| Err("파일이 손상되었습니다.".to_owned()));
        if sender
            .send((want, made.unwrap_or_else(Made::Failed)))
            .is_err()
        {
            return;
        }
        ctx.request_repaint();
    }
}

fn make(ctx: &Context, want: Want, task: &Task) -> Result<Made, String> {
    let (region, size, rgba) = match task {
        Task::Solid(model) => return Solid::new(&*model.mesh()?).map(|s| Made::Solid(Arc::new(s))),
        Task::Whole(picture, limit) => {
            let (size, rgba) = picture.whole(*limit)?;
            ([[0.0; 2], picture.size.map(|v| v as f64)], size, rgba)
        }
        Task::Part {
            picture,
            region,
            size,
            cut,
        } => (*region, *size, picture.part(*region, *size, *cut)?),
    };
    let mut image = ColorImage::from_rgba_unmultiplied(size, &rgba);
    drop(rgba);
    let mut levels = Vec::new();
    loop {
        let half = (image.width().min(image.height()) > 60).then(|| halved(&image));
        let name = format!("{want:?} {}", image.width());
        levels.push(ctx.load_texture(name, image, TextureOptions::LINEAR));
        match half {
            Some(half) => image = half,
            None => return Ok(Made::Picture(levels, region)),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The invented photographs, and a hand in place of the threads.
    struct Bench {
        pictures: Pictures,
        set: Set,
        hand: Sender<(Want, Made)>,
    }

    impl Bench {
        fn new() -> Self {
            let mut sets = modan3_study::demo().into_iter();
            let set = sets.find(|s| s.curves.len() > 1).unwrap();
            let (hand, finished) = channel();
            let sets = HashSet::from([set.id]);
            let pictures = Pictures::without_threads(&Context::default(), sets, finished);
            Self {
                pictures,
                set,
                hand,
            }
        }

        /// A frame in which these are on the screen.
        fn frame(&mut self, thumbs: &[usize], whole: Option<usize>) {
            self.pictures.collect();
            for i in thumbs {
                self.pictures.thumb(&self.set, *i, 100.0);
            }
            if let Some(i) = whole {
                self.pictures.whole(&self.set, i, 100.0);
            }
            self.pictures.settle();
        }

        /// What the threads would make next, one after the other.
        fn order(&self) -> Vec<(Kind, usize)> {
            let queue = lock(&self.pictures.shared.0);
            queue
                .jobs
                .iter()
                .rev()
                .map(|j| (j.0.kind, j.0.item))
                .collect()
        }

        fn want(&self, kind: Kind, item: usize) -> Want {
            let set = self.set.id;
            Want { kind, set, item }
        }

        fn finish(&self, want: Want, side: usize) {
            let image = ColorImage::filled([side, side], Color32::GRAY);
            let options = TextureOptions::LINEAR;
            let texture = self.pictures.ctx.load_texture("test", image, options);
            let made = Made::Picture(vec![texture], [[0.0; 2], [1.0; 2]]);
            self.hand.send((want, made)).unwrap();
        }
    }

    #[test]
    fn the_newest_wishes_come_first_and_what_is_out_of_sight_is_not_begun() {
        let mut b = Bench::new();
        b.frame(&[0, 1, 2, 3], None);
        let thumbs = |all: &[usize]| all.iter().map(|i| (Kind::Thumb, *i)).collect::<Vec<_>>();
        assert_eq!(b.order(), thumbs(&[0, 1, 2, 3]));
        // Scrolled on by one row.
        b.frame(&[2, 3, 4, 5], None);
        assert_eq!(b.order(), thumbs(&[4, 5, 2, 3]));
        // The large picture is what the user waits for.
        b.frame(&[2, 3, 4, 5], Some(1));
        assert_eq!(b.order()[0], (Kind::Whole, 1));
        assert_eq!(b.pictures.waiting(), 5);
        b.frame(&[], None);
        assert_eq!((b.order(), b.pictures.waiting()), (Vec::new(), 0));
    }

    #[test]
    fn a_picture_that_a_thread_already_makes_is_not_made_twice() {
        let mut b = Bench::new();
        b.frame(&[0, 1], None);
        let busy = b.want(Kind::Thumb, 0);
        lock(&b.pictures.shared.0).busy.insert(busy);
        b.frame(&[0, 1], None);
        assert_eq!(b.order(), [(Kind::Thumb, 1)]);
        b.finish(busy, 64);
        b.frame(&[0, 1], None);
        assert!(b.pictures.thumb(&b.set, 0, 100.0).ready().is_some());
    }

    #[test]
    fn memory_is_limited_but_what_is_seen_stays() {
        let mut b = Bench::new();
        let side = 16;
        let whole = |w: &Want| w.kind == Kind::Whole;
        let kept = |b: &Bench| -> Vec<usize> {
            let mut kept: Vec<usize> = b.pictures.made.keys().map(|w| w.item).collect();
            kept.sort_unstable();
            kept
        };
        for i in 0..6 {
            b.finish(b.want(Kind::Whole, i), side);
            b.frame(&[], Some(i));
        }
        // Room for four and a bit: the two that were not seen for the longest time go.
        b.pictures
            .forget(4 * 4 * side * side + 5, whole, Made::bytes);
        assert_eq!(kept(&b), [2, 3, 4, 5]);
        b.frame(&[], Some(3));
        b.pictures.forget(5, whole, Made::bytes);
        assert_eq!(kept(&b), [3]);
    }

    #[test]
    fn thumbnails_are_kept_by_number() {
        let mut b = Bench::new();
        for i in 0..THUMBS + 20 {
            b.finish(b.want(Kind::Thumb, i), 2);
            b.frame(&[], None);
        }
        assert_eq!(b.pictures.made.len(), THUMBS);
        assert!(!b.pictures.made.contains_key(&b.want(Kind::Thumb, 19)));
    }

    #[test]
    fn a_picture_of_a_set_that_is_gone_is_dropped_when_it_is_finished() {
        let mut b = Bench::new();
        b.frame(&[0], None);
        let want = b.want(Kind::Thumb, 0);
        lock(&b.pictures.shared.0).busy.insert(want);
        b.pictures.keep(HashSet::new());
        b.finish(want, 64);
        b.frame(&[], None);
        assert!(b.pictures.made.is_empty());
        assert!(lock(&b.pictures.shared.0).busy.is_empty());
    }

    #[test]
    fn a_photograph_fills_its_frame_around_all_landmarks() {
        let set = Bench::new().set;
        let photographed = |e: &&Entry| e.picture.is_some();
        for entry in set.entries.iter().filter(photographed) {
            let picture = entry.picture.as_ref().unwrap();
            for (margin, tall) in [(0.07, THUMB_TALL), (0.08, 400.0 / 359.0), (0.08, 1.14)] {
                let [low, high] = framed(entry, picture, margin, tall);
                for k in [0, 1] {
                    assert!(low[k] >= 0.0 && high[k] <= picture.size[k] as f64);
                    let inside = |at: [f64; 3]| (low[k]..=high[k]).contains(&at[k]);
                    assert!(entry.landmarks.iter().filter_map(|m| m.at()).all(inside));
                }
            }
        }
    }

    #[test]
    fn a_failure_is_told_for_the_right_specimen() {
        let mut b = Bench::new();
        b.frame(&[4], None);
        let failed = Made::Failed("파일이 없습니다.".to_owned());
        b.hand.send((b.want(Kind::Thumb, 4), failed)).unwrap();
        b.frame(&[4], None);
        assert!(matches!(b.pictures.thumb(&b.set, 4, 1.0), Loaded::Nothing));
        let why = b.pictures.problem(&b.set, 4).unwrap();
        assert_eq!(why, "사진을 열지 못했습니다. 파일이 없습니다.");
        assert_eq!(b.pictures.problem(&b.set, 5), None);
    }

    /// The folder of the copy may be away for a moment only.
    #[test]
    fn what_could_not_be_read_is_tried_again_when_it_comes_into_sight() {
        let mut b = Bench::new();
        let fail = |b: &mut Bench, kind| {
            let failed = Made::Failed("파일이 없습니다.".to_owned());
            b.hand.send((b.want(kind, 4), failed)).unwrap();
        };
        b.frame(&[4], Some(4));
        fail(&mut b, Kind::Thumb);
        fail(&mut b, Kind::Whole);
        for _ in 0..3 {
            b.frame(&[4], Some(4));
            // Not in every frame, or the window would never come to rest.
            assert_eq!(b.order(), []);
        }
        b.frame(&[], None);
        // Until it is there nothing changes.
        for _ in 0..2 {
            b.frame(&[], Some(4));
            assert_eq!(b.order(), [(Kind::Whole, 4)]);
            assert!(matches!(b.pictures.whole(&b.set, 4, 1.0), Loaded::Nothing));
        }
        fail(&mut b, Kind::Whole);
        b.frame(&[], Some(4));
        assert_eq!(b.order(), []);
        // Or when something says that it may be there again.
        b.pictures.try_again();
        b.frame(&[], Some(4));
        assert_eq!(b.order(), [(Kind::Whole, 4)]);
        assert!(b.pictures.problem(&b.set, 4).is_some());
        b.finish(b.want(Kind::Whole, 4), 64);
        b.frame(&[], Some(4));
        assert_eq!(b.order(), []);
        assert!(b.pictures.whole(&b.set, 4, 1.0).ready().is_some());
        // Nobody has asked for the small one since.
        assert_eq!(b.pictures.problem(&b.set, 4), None);
    }
}
