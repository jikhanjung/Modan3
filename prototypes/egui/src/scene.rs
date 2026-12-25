//! Draws a model and its landmarks into a texture that egui shows as an image.

use eframe::egui::{self, Vec2, vec2};
use eframe::egui_wgpu::{RenderState, wgpu};
use eframe::wgpu::util::DeviceExt as _;
use glam::{Mat4, Quat, Vec3, Vec4};
use modan3_core::mesh::Mesh;

use crate::pictures::Solid;
use crate::theme::MOUNT;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

/// Shared by all views, so rotating one rotates every one.
#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    pub rotation: Quat,
    pub zoom: f32,
    pub pan: Vec2,
    /// How far the eye is from the middle of the specimen, in radii of the ball around it.
    /// `None` is orthographic: no perspective, so proportions on screen are the proportions of
    /// the specimen.
    pub eye: Option<f32>,
}

/// The least distance from the eye that anything is drawn at, as a share of that of the middle:
/// a landmark may lie at the eye or behind it.
const NEAREST: f32 = 0.05;
/// Where the graphics card cuts off what is too near. Discs are lifted up to half way to the eye.
const CUT: f32 = 0.4 * NEAREST;

impl Default for Camera {
    fn default() -> Self {
        Self {
            rotation: Quat::IDENTITY,
            zoom: 0.94,
            pan: Vec2::ZERO,
            eye: None,
        }
    }
}

impl Camera {
    /// The same from another side.
    pub fn turned(self, side: Quat) -> Self {
        Self {
            rotation: side * self.rotation,
            ..self
        }
    }

    pub fn drag(&mut self, side: Quat, delta: Vec2, size: Vec2) {
        let k = 4.0 / size.min_elem().max(1.0);
        let turn = Quat::from_rotation_y(delta.x * k) * Quat::from_rotation_x(delta.y * k);
        self.rotation = (side.inverse() * turn * side * self.rotation).normalize();
    }

    /// Larger while the point `from_centre` of the view stays where it is.
    pub fn zoom_at(&mut self, from_centre: Vec2, factor: f32) {
        let zoom = (self.zoom * factor).clamp(0.1, 60.0);
        self.pan = from_centre + (self.pan - from_centre) * (zoom / self.zoom);
        self.zoom = zoom;
    }

    /// Unit-sphere model space to clip space. In perspective w is the distance from the eye as a
    /// share of that of the middle, so that the plane through the middle is as large as without.
    fn matrix(&self, size: Vec2) -> Mat4 {
        let m = size.min_elem().max(1.0);
        let mut away = Mat4::IDENTITY;
        let (deeper, middle) = match self.eye {
            None => (-0.1, 0.5),
            Some(eye) => {
                away.z_axis.w = -1.0 / eye;
                (-CUT / eye, 1.0 - CUT)
            }
        };
        let scale = Vec3::new(self.zoom * m / size.x, self.zoom * m / size.y, deeper);
        let shift = Vec3::new(
            2.0 * self.pan.x / size.x,
            -2.0 * self.pan.y / size.y,
            middle,
        );
        let shown = Mat4::from_translation(shift) * Mat4::from_scale(scale);
        shown * away * Mat4::from_quat(self.rotation)
    }

    /// The same without perspective. It shows the plane through the middle alike.
    fn flat(self) -> Self {
        Self { eye: None, ..self }
    }

    /// How far a place is from the eye, along the view and as a share of the distance of the
    /// middle. What is too near counts as just before the eye: it must not be drawn infinitely
    /// large or upside down.
    fn distance(&self, at: Vec3) -> f32 {
        self.eye
            .map_or(1.0, |eye| (1.0 - (self.rotation * at).z / eye).max(NEAREST))
    }

    /// Moves a place across the view, to so many times its distance from the line through the
    /// middle and the eye.
    fn spread(&self, at: Vec3, times: f32) -> Vec3 {
        let viewer = self.rotation.inverse() * Vec3::Z;
        at + (times - 1.0) * at.reject_from_normalized(viewer)
    }

    /// The direction from a place to the eye, turned as the view is: z points to the viewer.
    pub fn viewer(&self, from: Vec3) -> Vec3 {
        self.eye.map_or(Vec3::Z, |eye| {
            let seen = (self.rotation * from).truncate();
            (-seen).extend(eye * self.distance(from)).normalize()
        })
    }

    /// The ray under `at` (relative to the view's top left corner).
    pub fn ray(&self, at: Vec2, size: Vec2) -> (Vec3, Vec3) {
        let clip = |z| Vec3::new(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, z);
        let back = self.flat().matrix(size).inverse();
        let (near, far) = (
            back.transform_point3(clip(0.0)),
            back.transform_point3(clip(1.0)),
        );
        let Some(eye) = self.eye else {
            return (near, far - near);
        };
        let eye = self.rotation.inverse() * (eye * Vec3::Z);
        (eye, near.midpoint(far) - eye)
    }

    /// Where the ray under `at` meets the surface.
    pub fn pick(&self, mesh: &Mesh, at: Vec2, size: Vec2) -> Option<[f64; 3]> {
        let (origin, direction) = self.ray(at, size);
        let wide = |v: Vec3| v.to_array().map(f64::from);
        mesh.pick(wide(origin), wide(direction)).map(|h| h.point)
    }

    /// Relative to the view's top left corner.
    pub fn project(&self, at: Vec3, size: Vec2) -> Vec2 {
        let at = self.spread(at, 1.0 / self.distance(at));
        let clip = self.flat().matrix(size).transform_point3(at);
        vec2(0.5 + 0.5 * clip.x, 0.5 - 0.5 * clip.y) * size
    }

    /// The place under `at` that is as far from the viewer as another.
    pub fn beside(&self, other: Vec3, at: Vec2, size: Vec2) -> Vec3 {
        let matrix = self.flat().matrix(size);
        let depth = matrix.transform_point3(other).z;
        let clip = Vec3::new(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, depth);
        let flat = matrix.inverse().transform_point3(clip);
        self.spread(flat, self.distance(other))
    }

    /// Centre and radius of the disc for a landmark. It is lifted towards the viewer, but stays
    /// where it is on the screen and as large as it would be in the plane through the middle.
    /// `over` is the little more that lays one disc on another. In perspective it is a share of
    /// the distance, or it would be lost in rounding far behind the model.
    fn disc(&self, at: Vec3, lift: f32, over: f32, radius: f32) -> [f32; 4] {
        let back = self.rotation.inverse();
        let Some(eye) = self.eye else {
            return (at + (lift + over) * (back * Vec3::Z))
                .extend(radius)
                .to_array();
        };
        // On the line to the eye, and not more than half way.
        let before = self.distance(at);
        let lifted = (before - lift / eye).max(0.5 * before) * (1.0 - over / eye);
        let across = lifted / before * (self.rotation * at).truncate();
        let middle = back * across.extend(eye * (1.0 - lifted));
        middle.extend(lifted * radius).to_array()
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view: Mat4,
    rotation: Mat4,
    /// Where the eye is once the model is turned. Without perspective it is infinitely far away:
    /// w is 0.
    eye: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    placement: [f32; 4],
    color: [f32; 4],
}

/// A model on the graphics card.
pub struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

pub struct Scene {
    solid: wgpu::RenderPipeline,
    /// Lets the landmarks that something is in front of show through, but only just.
    ghost: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    disc: Geometry,
    /// What only the drawing needs, for the sizes that were drawn last.
    sheets: Vec<Sheet>,
}

struct Target {
    id: egui::TextureId,
    pixels: [u32; 2],
    shown: wgpu::TextureView,
}

struct Sheet {
    pixels: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// As many sizes as there are on one screen.
const SHEETS: usize = 5;

/// One view's render target.
#[derive(Default)]
pub struct View {
    target: Option<Target>,
}

impl View {
    pub fn free(self, state: &RenderState) {
        if let Some(target) = self.target {
            state.renderer.write().free_texture(&target.id);
        }
    }
}

const VERTEX: usize = 28;

/// Whether the buffers for `mesh` stay below wgpu's default limit of 256 MiB each.
pub fn fits(mesh: &Mesh) -> bool {
    const LIMIT: usize = 256 << 20;
    mesh.vertices().len() * VERTEX <= LIMIT && mesh.triangles().len() * 12 <= LIMIT
}

impl Scene {
    pub fn new(state: &RenderState) -> Self {
        let device = &state.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let geometry = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
        let instance = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4];
        let pipeline = |entry, compare, target: wgpu::ColorTargetState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: VERTEX as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &geometry,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: 32,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &instance,
                        }),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &[Some(target)],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(compare == wgpu::CompareFunction::Less),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let clear = wgpu::ColorTargetState {
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            ..COLOR.into()
        };
        let solid = pipeline("fs_main", wgpu::CompareFunction::Less, COLOR.into());
        let ghost = pipeline("fs_ghost", wgpu::CompareFunction::GreaterEqual, clear);
        // A fan around the middle.
        const AROUND: u32 = 40;
        let mut corners = vec![[0.0; 7]];
        corners.extend((0..AROUND).map(|i| {
            let (y, x) = (std::f32::consts::TAU * i as f32 / AROUND as f32).sin_cos();
            [x, y, 0.0, 0.0, 0.0, 1.0, 1.0]
        }));
        let fan: Vec<[u32; 3]> = (0..AROUND)
            .map(|i| [0, i + 1, (i + 1) % AROUND + 1])
            .collect();
        Self {
            solid,
            ghost,
            layout,
            disc: upload(device, &corners, &fan),
            sheets: Vec::new(),
        }
    }

    pub fn upload(state: &RenderState, solid: &Solid) -> Geometry {
        let corners: Vec<[f32; 7]> = solid
            .mesh
            .vertices()
            .iter()
            .zip(&solid.normals)
            .zip(&solid.relief)
            .map(|((v, n), r)| {
                let [x, y, z] = v.map(|c| c as f32);
                [x, y, z, n.x, n.y, n.z, *r]
            })
            .collect();
        upload(&state.device, &corners, solid.mesh.triangles())
    }

    /// Renders and returns the texture to show. `size` is in points, `dot` the radius of a
    /// landmark in them.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        state: &RenderState,
        view: &mut View,
        model: &Geometry,
        camera: &Camera,
        size: Vec2,
        pixels_per_point: f32,
        landmarks: &[(Vec3, egui::Color32)],
        dot: f32,
    ) -> egui::TextureId {
        let device = &state.device;
        let most = device.limits().max_texture_dimension_2d;
        let pixels =
            [size.x, size.y].map(|v| ((v * pixels_per_point).round() as u32).clamp(1, most));
        let target = match view.target.take() {
            Some(target) if target.pixels == pixels => target,
            old => {
                if let Some(old) = old {
                    state.renderer.write().free_texture(&old.id);
                }
                Target::new(state, pixels)
            }
        };
        let sheet = match self.sheets.iter().position(|s| s.pixels == pixels) {
            Some(known) => self.sheets.remove(known),
            None => Sheet::new(device, pixels),
        };

        let uniforms = Uniforms {
            view: camera.matrix(size),
            rotation: Mat4::from_quat(camera.rotation),
            eye: (camera.eye).map_or(Vec4::Z, |eye| Vec4::new(0.0, 0.0, eye, 1.0)),
        };
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let mut instances = vec![Instance {
            placement: [0.0, 0.0, 0.0, 1.0],
            color: [0.0; 4],
        }];
        // In front of the ribs and furrows around them, but hidden by what is well before them.
        let radius = 2.0 * dot / (camera.zoom * size.min_elem().max(1.0));
        let lift = (1.6 * radius).max(0.16);
        for (at, color) in landmarks {
            let [r, g, b, _] = color.to_normalized_gamma_f32();
            for (over, scale, color) in [
                (0.0, 1.0 + 1.25 / dot, [1.0, 1.0, 1.0, 1.0]),
                (0.001, 1.0, [r, g, b, 1.0]),
            ] {
                instances.push(Instance {
                    placement: camera.disc(*at, lift, over, scale * radius),
                    color,
                });
            }
        }
        let count = instances.len() as u32;
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&instances),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let [r, g, b, _] = MOUNT.to_normalized_gamma_f32().map(f64::from);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &sheet.samples,
                    resolve_target: Some(&target.shown),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &sheet.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(1, instances.slice(..));
            for (pipeline, geometry, range) in [
                (&self.solid, model, 0..1),
                (&self.ghost, &self.disc, 1..count),
                (&self.solid, &self.disc, 1..count),
            ] {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, geometry.vertices.slice(..));
                pass.set_index_buffer(geometry.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..geometry.count, 0, range);
            }
        }
        state.queue.submit([encoder.finish()]);
        self.sheets.insert(0, sheet);
        self.sheets.truncate(SHEETS);
        view.target.insert(target).id
    }
}

impl Target {
    fn new(state: &RenderState, pixels: [u32; 2]) -> Self {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let shown = texture(&state.device, pixels, 1, COLOR, usage);
        let linear = wgpu::FilterMode::Linear;
        let mut renderer = state.renderer.write();
        Self {
            id: renderer.register_native_texture(&state.device, &shown, linear),
            pixels,
            shown,
        }
    }
}

impl Sheet {
    fn new(device: &wgpu::Device, pixels: [u32; 2]) -> Self {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        Self {
            pixels,
            samples: texture(device, pixels, SAMPLES, COLOR, usage),
            depth: texture(device, pixels, SAMPLES, DEPTH, usage),
        }
    }
}

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

fn upload(device: &wgpu::Device, corners: &[[f32; 7]], triangles: &[[u32; 3]]) -> Geometry {
    let buffer = |contents, usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    };
    Geometry {
        vertices: buffer(bytemuck::cast_slice(corners), wgpu::BufferUsages::VERTEX),
        indices: buffer(bytemuck::cast_slice(triangles), wgpu::BufferUsages::INDEX),
        count: triangles.len() as u32 * 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid() -> Solid {
        let sets = modan3_study::demo();
        let model = sets.last().and_then(|s| s.entries[0].model.clone());
        let mesh = model.expect("the last set is one of scans").mesh();
        Solid::new(&mesh.expect("it is always there")).expect("the model has a surface")
    }

    const SIZE: Vec2 = vec2(400.0, 300.0);
    /// Without perspective, and from the nearest to the farthest eye.
    const EYES: [Option<f32>; 4] = [None, Some(2.0), Some(2.7), Some(4.0)];

    /// From many sides, at many places and in many sizes.
    fn cameras(eye: f32) -> Vec<Camera> {
        let mut all = Vec::new();
        for turn in 0..12 {
            let turn = turn as f32;
            for (zoom, pan) in [
                (0.94, Vec2::ZERO),
                (0.1, vec2(90.0, -40.0)),
                (7.0, vec2(-300.0, 210.0)),
            ] {
                all.push(Camera {
                    rotation: Quat::from_rotation_y(0.9 * turn) * Quat::from_rotation_x(0.4 * turn),
                    zoom,
                    pan,
                    eye: Some(eye),
                });
            }
        }
        all
    }

    /// Places in the ball, also on its surface.
    fn places() -> Vec<Vec3> {
        let one = |k: u32| {
            let k = k as f32;
            let on = Vec3::new((2.1 * k).sin(), (1.3 * k).cos(), (0.7 * k + 1.0).sin());
            (0.25 * (k % 5.0)) * on.normalize()
        };
        (0..40).map(one).collect()
    }

    #[test]
    fn a_picked_point_is_drawn_where_it_was_picked_whatever_the_rotation() {
        let solid = solid();
        for eye in EYES {
            let mut camera = Camera {
                eye,
                ..Camera::default()
            };
            let mut hits = [0; 3];
            for step in 0..10 {
                // The animal lies in the middle, but not always at its sides.
                for (n, from) in [vec2(9.0, -6.0), vec2(45.0, 10.0), vec2(-30.0, -65.0)]
                    .into_iter()
                    .enumerate()
                {
                    let at = SIZE / 2.0 + from;
                    let Some(hit) = camera.pick(&solid.mesh, at, SIZE) else {
                        continue;
                    };
                    hits[n] += 1;
                    let hit = Vec3::from_array(hit.map(|v| v as f32));
                    let seen = camera.project(hit, SIZE);
                    let place = format!("eye {eye:?}, step {step}: {seen:?}");
                    assert!((seen - at).length() < 0.05, "{place}");
                }
                camera.drag(Quat::IDENTITY, vec2(6.0, 10.0), SIZE);
            }
            assert!(hits[0] == 10 && hits[1] > 2 && hits[2] > 2, "{hits:?}");
        }
    }

    #[test]
    fn perspective_enlarges_what_is_nearer_before_the_view_is_zoomed_and_moved() {
        for eye in [2.0, 2.7, 4.0] {
            for camera in cameras(eye) {
                for at in places() {
                    let seen = camera.rotation * at;
                    let larger = eye / (eye - seen.z);
                    let points = 0.5 * camera.zoom * SIZE.min_elem() * larger;
                    let expected = SIZE / 2.0 + camera.pan + points * vec2(seen.x, -seen.y);
                    let found = camera.project(at, SIZE);
                    let close = 1e-5 * (100.0 + points);
                    assert!(
                        (found - expected).length() < close,
                        "{found:?} {expected:?}"
                    );
                    // The graphics card does the same.
                    let clip = camera.matrix(SIZE).project_point3(at);
                    let drawn = vec2(0.5 + 0.5 * clip.x, 0.5 - 0.5 * clip.y) * SIZE;
                    assert!(
                        (drawn - expected).length() < close,
                        "{drawn:?} {expected:?}"
                    );
                    assert!((0.0..1.0).contains(&clip.z), "{clip:?}");
                }
            }
        }
    }

    #[test]
    fn the_plane_through_the_middle_is_the_same_with_and_without_perspective() {
        for camera in cameras(2.4) {
            for at in places() {
                let seen = camera.rotation * at;
                let at = camera.rotation.inverse() * seen.with_z(0.0);
                let gap = camera.project(at, SIZE) - camera.flat().project(at, SIZE);
                assert!(gap.length() < 1e-3 * camera.zoom.max(1.0), "{gap:?}");
            }
        }
    }

    #[test]
    fn a_place_at_the_eye_or_behind_it_is_neither_infinite_nor_upside_down() {
        for camera in cameras(3.0) {
            for z in [2.8, 2.9, 3.0, 3.1, 50.0, 1e6] {
                let at = camera.rotation.inverse() * Vec3::new(0.3, -0.2, z);
                let from_middle = camera.project(at, SIZE) - SIZE / 2.0 - camera.pan;
                assert!(from_middle.x.is_finite() && from_middle.y.is_finite());
                // Never larger than where it is nearest. Of a far place fewer digits are known.
                let near = (1.0_f32 - z / 3.0).max(NEAREST);
                let points = 0.5 * camera.zoom * SIZE.min_elem() / near;
                let wrong = (from_middle / points - vec2(0.3, 0.2)).length();
                assert!(wrong < 0.01 + 1e-6 * z, "{z}: {from_middle:?}");
                assert!(camera.viewer(at).is_normalized() && camera.viewer(at).z > 0.0);
                let [x, y, depth, radius] = camera.disc(at, 0.2, 0.001, 0.03);
                let clip = camera.matrix(SIZE) * Vec4::new(x, y, depth, 1.0);
                assert!(clip.w > CUT && radius > 0.0, "{z}: {clip:?}");
                let to = camera.beside(at, vec2(30.0, 40.0), SIZE);
                let gap = (camera.project(to, SIZE) - vec2(30.0, 40.0)).length();
                assert!(gap < 0.01 + 1e-6 * z * points, "{z}: {gap}");
            }
        }
    }

    #[test]
    fn the_viewer_is_where_the_eye_is() {
        for camera in cameras(2.5) {
            for at in places() {
                let seen = camera.rotation * at;
                let far = (2.5 * Vec3::Z - seen).length();
                let gap = seen + far * camera.viewer(at) - 2.5 * Vec3::Z;
                assert!(gap.length() < 1e-5, "{gap:?}");
                assert_eq!(camera.flat().viewer(at), Vec3::Z);
            }
        }
    }

    #[test]
    fn a_landmark_is_lifted_without_leaving_its_place_or_growing() {
        for eye in EYES {
            for camera in cameras(4.0) {
                let camera = Camera { eye, ..camera };
                let matrix = camera.matrix(SIZE);
                let points = 0.5 * camera.zoom * SIZE.min_elem();
                for at in places() {
                    let drawn = |at: Vec3| {
                        let clip = matrix.project_point3(at);
                        (vec2(0.5 + 0.5 * clip.x, 0.5 - 0.5 * clip.y) * SIZE, clip.z)
                    };
                    let place = |over: f32| {
                        let [x, y, z, radius] = camera.disc(at, 0.16, over, 4.5 / points);
                        (Vec3::new(x, y, z), radius)
                    };
                    let (middle, radius) = place(0.0);
                    let edge = middle + camera.rotation.inverse() * (radius * Vec3::X);
                    let ((seen, depth), (edge, _)) = (drawn(middle), drawn(edge));
                    let close = 1e-5 * (100.0 + points);
                    assert!((seen - camera.project(at, SIZE)).length() < close);
                    assert!(((edge - seen).length() - 4.5).abs() < close);
                    // The one with the colour lies on the white one, which is its rim.
                    let above = drawn(place(0.001).0).1;
                    assert!(0.0 < above && above < depth && depth < drawn(at).1);
                }
            }
        }
    }

    #[test]
    fn a_landmark_far_behind_the_model_keeps_its_colour() {
        for eye in [2.0, 2.7, 4.0] {
            for camera in cameras(eye) {
                for z in [-3.0, -10.0, -40.0, -100.0] {
                    let at = camera.rotation.inverse() * Vec3::new(0.3, -0.2, z);
                    let depth = |over| {
                        let [x, y, z, _] = camera.disc(at, 0.16, over, 0.03);
                        let clip = camera.matrix(SIZE).project_point3(Vec3::new(x, y, z));
                        clip.z
                    };
                    let (white, coloured) = (depth(0.0), depth(0.001));
                    assert!(coloured + 1e-7 < white, "{z}: {coloured} {white}");
                }
            }
        }
    }

    #[test]
    fn a_point_moves_in_the_plane_of_the_view() {
        for eye in EYES {
            let camera = Camera {
                eye,
                ..Camera::default()
            };
            let camera = camera.turned(Quat::from_rotation_y(0.7));
            let from = Vec3::new(0.3, -0.2, 0.4);
            let at = vec2(120.0, 200.0);
            let to = camera.beside(from, at, SIZE);
            assert!((camera.project(to, SIZE) - at).length() < 0.01);
            let away = camera.rotation * (to - from);
            assert!(away.z.abs() < 1e-4, "{away:?}");
        }
    }

    #[test]
    fn dragging_a_view_from_another_side_turns_it_like_the_first() {
        let side = Quat::from_rotation_x(-1.2);
        let mut one = Camera::default().turned(side);
        let mut linked = Camera::default();
        one.drag(Quat::IDENTITY, vec2(20.0, 8.0), SIZE);
        linked.drag(side, vec2(20.0, 8.0), SIZE);
        assert!(linked.turned(side).rotation.angle_between(one.rotation) < 1e-3);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        for eye in EYES {
            let mut camera = Camera {
                eye,
                ..Camera::default()
            };
            let at = vec2(300.0, 90.0);
            // Whatever its depth.
            let places = [-0.9, 0.0, 0.8].map(|z| camera.beside(z * Vec3::Z, at, SIZE));
            camera.zoom_at(at - SIZE / 2.0, 2.5);
            for place in places {
                assert!((camera.project(place, SIZE) - at).length() < 0.01);
            }
        }
    }
}
