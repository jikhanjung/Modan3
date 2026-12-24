//! Draws a model and its landmarks into a texture that egui shows as an image.

use eframe::egui::{self, Vec2, vec2};
use eframe::egui_wgpu::{RenderState, wgpu};
use eframe::wgpu::util::DeviceExt as _;
use glam::{Mat4, Quat, Vec3};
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
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            rotation: Quat::IDENTITY,
            zoom: 0.94,
            pan: Vec2::ZERO,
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

    /// Unit-sphere model space to clip space. Orthographic: no perspective, so
    /// proportions on screen are the proportions of the specimen.
    fn matrix(&self, size: Vec2) -> Mat4 {
        let m = size.min_elem().max(1.0);
        let scale = Vec3::new(self.zoom * m / size.x, self.zoom * m / size.y, -0.1);
        let shift = Vec3::new(2.0 * self.pan.x / size.x, -2.0 * self.pan.y / size.y, 0.5);
        Mat4::from_translation(shift) * Mat4::from_scale(scale) * Mat4::from_quat(self.rotation)
    }

    /// The ray under `at` (relative to the view's top left corner).
    pub fn ray(&self, at: Vec2, size: Vec2) -> (Vec3, Vec3) {
        let clip = |z| Vec3::new(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, z);
        let back = self.matrix(size).inverse();
        let (near, far) = (
            back.transform_point3(clip(0.0)),
            back.transform_point3(clip(1.0)),
        );
        (near, far - near)
    }

    /// Where the ray under `at` meets the surface.
    pub fn pick(&self, mesh: &Mesh, at: Vec2, size: Vec2) -> Option<[f64; 3]> {
        let (origin, direction) = self.ray(at, size);
        let wide = |v: Vec3| v.to_array().map(f64::from);
        mesh.pick(wide(origin), wide(direction)).map(|h| h.point)
    }

    /// Relative to the view's top left corner.
    pub fn project(&self, at: Vec3, size: Vec2) -> Vec2 {
        let clip = self.matrix(size).transform_point3(at);
        vec2(0.5 + 0.5 * clip.x, 0.5 - 0.5 * clip.y) * size
    }

    /// The place under `at` that is as far from the viewer as another.
    pub fn beside(&self, other: Vec3, at: Vec2, size: Vec2) -> Vec3 {
        let matrix = self.matrix(size);
        let depth = matrix.transform_point3(other).z;
        let clip = Vec3::new(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, depth);
        matrix.inverse().transform_point3(clip)
    }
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

        let uniforms = [camera.matrix(size), Mat4::from_quat(camera.rotation)];
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&uniforms),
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
        let viewer = camera.rotation.inverse() * Vec3::Z;
        let radius = 2.0 * dot / (camera.zoom * size.min_elem().max(1.0));
        let lift = (1.6 * radius).max(0.16);
        for (at, color) in landmarks {
            let [r, g, b, _] = color.to_normalized_gamma_f32();
            for (lift, scale, color) in [
                (lift, 1.0 + 1.25 / dot, [1.0, 1.0, 1.0, 1.0]),
                (lift + 0.001, 1.0, [r, g, b, 1.0]),
            ] {
                let p = *at + lift * viewer;
                instances.push(Instance {
                    placement: [p.x, p.y, p.z, scale * radius],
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

    #[test]
    fn a_picked_point_is_drawn_where_it_was_picked_whatever_the_rotation() {
        let size = vec2(400.0, 300.0);
        let solid = solid();
        let mut camera = Camera::default();
        let at = size / 2.0 + vec2(9.0, -6.0);
        for step in 0..20 {
            let hit = camera
                .pick(&solid.mesh, at, size)
                .expect("the animal lies in the middle");
            let hit = Vec3::from_array(hit.map(|v| v as f32));
            let seen = camera.project(hit, size);
            assert!((seen - at).length() < 0.05, "step {step}: {seen:?}");
            camera.drag(Quat::IDENTITY, vec2(3.0, 5.0), size);
        }
    }

    #[test]
    fn a_point_moves_in_the_plane_of_the_view() {
        let size = vec2(400.0, 300.0);
        let camera = Camera::default().turned(Quat::from_rotation_y(0.7));
        let from = Vec3::new(0.3, -0.2, 0.4);
        let at = vec2(120.0, 200.0);
        let to = camera.beside(from, at, size);
        assert!((camera.project(to, size) - at).length() < 0.01);
        let away = camera.rotation * (to - from);
        assert!(away.z.abs() < 1e-4, "{away:?}");
    }

    #[test]
    fn dragging_a_view_from_another_side_turns_it_like_the_first() {
        let size = vec2(400.0, 300.0);
        let side = Quat::from_rotation_x(-1.2);
        let mut one = Camera::default().turned(side);
        let mut linked = Camera::default();
        one.drag(Quat::IDENTITY, vec2(20.0, 8.0), size);
        linked.drag(side, vec2(20.0, 8.0), size);
        assert!(linked.turned(side).rotation.angle_between(one.rotation) < 1e-3);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let size = vec2(400.0, 300.0);
        let mut camera = Camera::default();
        let at = vec2(300.0, 90.0);
        let before = camera.ray(at, size).0;
        camera.zoom_at(at - size / 2.0, 2.5);
        assert!((camera.ray(at, size).0 - before).length() < 1e-4);
    }
}
