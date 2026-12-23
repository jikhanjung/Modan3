//! Draws a mesh and its landmarks into a texture that egui shows as an image.

use eframe::egui;
use eframe::egui_wgpu::{RenderState, wgpu};
use eframe::wgpu::util::DeviceExt as _;
use glam::{Mat4, Quat, Vec3};
use modan3_core::mesh::Mesh;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

/// Shared by all views, so rotating one rotates every one.
#[derive(Clone, Copy)]
pub struct Camera {
    pub rotation: Quat,
    pub zoom: f32,
    pub pan: egui::Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            rotation: Quat::IDENTITY,
            zoom: 0.9,
            pan: egui::Vec2::ZERO,
        }
    }
}

impl Camera {
    pub fn drag(&mut self, delta: egui::Vec2, size: egui::Vec2) {
        let k = 4.0 / size.min_elem().max(1.0);
        let turn = Quat::from_rotation_y(delta.x * k) * Quat::from_rotation_x(delta.y * k);
        self.rotation = (turn * self.rotation).normalize();
    }

    /// Unit-sphere model space to clip space. Orthographic: no perspective, so
    /// proportions on screen are the proportions of the specimen.
    fn matrix(&self, size: egui::Vec2) -> Mat4 {
        let m = size.min_elem().max(1.0);
        let scale = Vec3::new(self.zoom * m / size.x, self.zoom * m / size.y, -0.1);
        let shift = Vec3::new(2.0 * self.pan.x / size.x, -2.0 * self.pan.y / size.y, 0.5);
        Mat4::from_translation(shift) * Mat4::from_scale(scale) * Mat4::from_quat(self.rotation)
    }

    /// The ray under `at` (relative to the view's top left corner).
    pub fn ray(&self, at: egui::Vec2, size: egui::Vec2) -> (Vec3, Vec3) {
        let clip = |z| Vec3::new(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, z);
        let back = self.matrix(size).inverse();
        let (near, far) = (
            back.transform_point3(clip(0.0)),
            back.transform_point3(clip(1.0)),
        );
        (near, far - near)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    placement: [f32; 4],
    color: [f32; 4],
}

struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

pub struct Scene {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    mesh: Geometry,
    ball: Geometry,
    pub triangles: usize,
}

/// One view's render target.
#[derive(Default)]
pub struct View {
    target: Option<(
        egui::TextureId,
        [u32; 2],
        wgpu::TextureView,
        wgpu::TextureView,
        wgpu::TextureView,
    )>,
}

/// Whether the buffers for `mesh` stay below wgpu's default limit of 256 MiB each.
pub fn fits(mesh: &Mesh) -> bool {
    const LIMIT: usize = 256 << 20;
    mesh.vertices().len() * 24 <= LIMIT && mesh.triangles().len() * 12 <= LIMIT
}

impl Scene {
    /// `mesh` must already be centred and scaled to the unit sphere.
    pub fn new(state: &RenderState, mesh: &Mesh) -> Self {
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
        let geometry = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let instance = wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 24,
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
                entry_point: Some("fs_main"),
                targets: &[Some(COLOR.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout,
            triangles: mesh.triangles().len(),
            mesh: upload(device, mesh),
            ball: upload(device, &crate::shapes::sphere(12)),
        }
    }

    /// Renders and returns the texture to show. `pixels` is in physical pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        state: &RenderState,
        view: &mut View,
        camera: &Camera,
        size: egui::Vec2,
        pixels: [u32; 2],
        color: [f32; 3],
        landmarks: &[Vec3],
    ) -> egui::TextureId {
        let device = &state.device;
        if view.target.as_ref().is_none_or(|t| t.1 != pixels) {
            let texture = |samples, format, usage| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: None,
                        size: wgpu::Extent3d {
                            width: pixels[0],
                            height: pixels[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
            let shown = texture(1, COLOR, attach | wgpu::TextureUsages::TEXTURE_BINDING);
            let mut renderer = state.renderer.write();
            if let Some(old) = &view.target {
                renderer.free_texture(&old.0);
            }
            let id = renderer.register_native_texture(device, &shown, wgpu::FilterMode::Linear);
            view.target = Some((
                id,
                pixels,
                shown,
                texture(SAMPLES, COLOR, attach),
                texture(SAMPLES, DEPTH, attach),
            ));
        }
        let Some((id, _, shown, samples, depth)) = &view.target else {
            return egui::TextureId::default();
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
            color: [color[0], color[1], color[2], 1.0],
        }];
        instances.extend(landmarks.iter().map(|p| Instance {
            placement: [p.x, p.y, p.z, 0.025],
            color: [1.0, 0.2, 0.1, 1.0],
        }));
        let count = instances.len() as u32;
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&instances),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: samples,
                    resolve_target: Some(shown),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.08,
                            g: 0.09,
                            b: 0.11,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(1, instances.slice(..));
            for (geometry, range) in [(&self.mesh, 0..1), (&self.ball, 1..count)] {
                pass.set_vertex_buffer(0, geometry.vertices.slice(..));
                pass.set_index_buffer(geometry.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..geometry.count, 0, range);
            }
        }
        state.queue.submit([encoder.finish()]);
        *id
    }
}

fn upload(device: &wgpu::Device, mesh: &Mesh) -> Geometry {
    let data: Vec<[f32; 6]> = mesh
        .vertices()
        .iter()
        .zip(mesh.normals())
        .map(|(v, n)| [v[0], v[1], v[2], n[0], n[1], n[2]].map(|c| c as f32))
        .collect();
    let buffer = |contents, usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    };
    Geometry {
        vertices: buffer(bytemuck::cast_slice(&data), wgpu::BufferUsages::VERTEX),
        indices: buffer(
            bytemuck::cast_slice(mesh.triangles()),
            wgpu::BufferUsages::INDEX,
        ),
        count: mesh.triangles().len() as u32 * 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_ray_hits_the_near_side_whatever_the_rotation() {
        let size = egui::vec2(400.0, 300.0);
        let ball = crate::shapes::sphere(48);
        let mut camera = Camera::default();
        for step in 0..20 {
            let (origin, direction) = camera.ray(size / 2.0, size);
            let hit = ball
                .pick(
                    origin.to_array().map(f64::from),
                    direction.to_array().map(f64::from),
                )
                .expect("the ball fills the centre");
            let p = Vec3::from_array(hit.point.map(|v| v as f32));
            let seen = camera.rotation * p;
            assert!((seen - Vec3::Z).length() < 0.05, "step {step}: {seen}");
            camera.drag(egui::vec2(37.0, 21.0), size);
        }
    }
}
