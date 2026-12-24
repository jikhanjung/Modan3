//! Models on the graphics card and the views of them, shared by all screens.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui::{Color32, TextureId, Vec2};
use eframe::egui_wgpu::RenderState;
use glam::Vec3;

use crate::pictures::{Kind, Solid, Want};
use crate::scene::{Camera, Geometry, Scene, View};

/// What tells apart the views that are kept: a name, for a stamp the set of its specimen and
/// otherwise 0, and a number.
pub type Place = (&'static str, u64, usize);

pub struct Models {
    graphics: RenderState,
    scene: Scene,
    loaded: HashMap<Want, Geometry>,
    views: HashMap<Place, Shown>,
    frame: u64,
}

#[derive(Default)]
struct Shown {
    view: View,
    drawn: Option<(Look, TextureId)>,
    /// The frame in which it was on the screen last.
    used: u64,
}

/// All that decides how a model looks in a view.
#[derive(PartialEq, Clone)]
pub struct Look {
    pub model: Want,
    pub camera: Camera,
    pub size: Vec2,
    pub pixels_per_point: f32,
    pub landmarks: Vec<(Vec3, Color32)>,
    /// Radius of a landmark.
    pub dot: f32,
}

/// Views that are kept for later, such as the stamps of a contact sheet.
const VIEWS: usize = 500;

impl Models {
    pub fn new(graphics: RenderState) -> Self {
        Self {
            scene: Scene::new(&graphics),
            graphics,
            loaded: HashMap::new(),
            views: HashMap::new(),
            frame: 0,
        }
    }

    /// Frees what has not been shown for the longest time and models that are no longer in memory.
    /// Call once per frame.
    pub fn settle(&mut self, solids: &HashSet<Want>) {
        self.loaded.retain(|want, _| solids.contains(want));
        if self.views.len() > VIEWS {
            let mut all: Vec<_> = self.views.iter().map(|(k, v)| (v.used, *k)).collect();
            all.sort_unstable_by_key(|a| a.0);
            let old = all.iter().take(all.len() - VIEWS);
            for (_, key) in old.filter(|a| a.0 < self.frame) {
                if let Some(shown) = self.views.remove(key) {
                    shown.view.free(&self.graphics);
                }
            }
        }
        self.frame += 1;
    }

    /// Drops the stamps of all sets but these.
    pub fn keep(&mut self, sets: &HashSet<u64>) {
        let gone = |place: &Place| place.1 != 0 && !sets.contains(&place.1);
        let gone: Vec<Place> = self.views.keys().copied().filter(gone).collect();
        for place in gone {
            if let Some(shown) = self.views.remove(&place) {
                shown.view.free(&self.graphics);
            }
        }
    }

    /// The picture of a stamp that was drawn before, and whether it is as it should be now. It may
    /// have another size.
    pub fn stamp(&mut self, place: Place, wanted: &Look) -> Option<(TextureId, bool)> {
        let shown = self.views.get_mut(&place)?;
        shown.used = self.frame;
        let (look, id) = shown.drawn.as_ref()?;
        Some((*id, look == wanted))
    }

    /// The picture of a model.
    pub fn draw(&mut self, place: Place, wanted: Look, solid: &Arc<Solid>) -> TextureId {
        let geometry = (self.loaded.entry(wanted.model))
            .or_insert_with(|| Scene::upload(&self.graphics, solid));
        let shown = self.views.entry(place).or_default();
        shown.used = self.frame;
        if let Some((look, id)) = &shown.drawn
            && *look == wanted
        {
            return *id;
        }
        let id = self.scene.render(
            &self.graphics,
            &mut shown.view,
            geometry,
            &wanted.camera,
            wanted.size,
            wanted.pixels_per_point,
            &wanted.landmarks,
            wanted.dot,
        );
        shown.drawn = Some((wanted, id));
        id
    }
}

/// The model of a specimen as [`crate::pictures::Pictures`] knows it.
pub fn want(set: u64, item: usize) -> Want {
    Want {
        kind: Kind::Solid,
        set,
        item,
    }
}
