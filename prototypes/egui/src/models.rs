//! Models on the graphics card and the views of them, shared by all screens.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{Color32, TextureId, Ui, Vec2};
use eframe::egui_wgpu::RenderState;
use glam::Vec3;

use crate::pictures::{Solid, Want};
use crate::scene::{Camera, Geometry, Scene, View};

pub struct Models {
    graphics: RenderState,
    scene: Scene,
    loaded: HashMap<Want, Geometry>,
    views: HashMap<(&'static str, usize), (View, Option<Drawn>)>,
}

#[derive(PartialEq)]
struct Drawn {
    model: Want,
    camera: Camera,
    size: Vec2,
    pixels_per_point: f32,
    landmarks: Vec<(Vec3, Color32)>,
    dot: f32,
    id: TextureId,
}

impl Models {
    pub fn new(graphics: RenderState) -> Self {
        Self {
            scene: Scene::new(&graphics),
            graphics,
            loaded: HashMap::new(),
            views: HashMap::new(),
        }
    }

    /// The picture of a model, `size` points large. `view` tells apart what is on the screen at
    /// the same time.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ui: &Ui,
        size: Vec2,
        view: (&'static str, usize),
        (model, solid): (Want, &Arc<Solid>),
        camera: Camera,
        landmarks: Vec<(Vec3, Color32)>,
        dot: f32,
    ) -> TextureId {
        let geometry = self
            .loaded
            .entry(model)
            .or_insert_with(|| Scene::upload(&self.graphics, solid));
        let (target, drawn) = self.views.entry(view).or_default();
        let mut now = Drawn {
            model,
            camera,
            size,
            pixels_per_point: ui.pixels_per_point(),
            landmarks,
            dot,
            id: drawn.as_ref().map(|d| d.id).unwrap_or_default(),
        };
        if drawn.as_ref() != Some(&now) {
            now.id = self.scene.render(
                &self.graphics,
                target,
                geometry,
                &camera,
                size,
                now.pixels_per_point,
                &now.landmarks,
                dot,
            );
        }
        let id = now.id;
        *drawn = Some(now);
        id
    }
}
