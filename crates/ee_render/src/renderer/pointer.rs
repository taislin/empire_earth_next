//! Hardware/software pointer sprite pass (R3.9): draws the mouse cursor sprite (and optional shift-mode overlay)
//! as the final `wgpu` pass, after the `iced` UI overlay so the cursor always stays on top.

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use super::frame::Rect;
use super::targets::FrameTargets;
use super::textures::{TextureId, Textures};
use super::world2d::screen_to_clip;

/// The game's transparent colour key for pointer PNGs: pure blue (`[0, 0, 255]`).
pub const POINTER_COLOR_KEY: [u8; 3] = [0, 0, 255];

/// Default logical size of a pointer sprite (32 x 32 logical pixels).
pub const POINTER_LOGICAL_SIZE: [f32; 2] = [32.0, 32.0];

const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;

struct In {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(v: In) -> Out {
    return Out(vec4<f32>(v.position, 0.0, 1.0), v.uv);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, smp, in.uv);
}
"#;

/// CPU description of the pointer sprite drawn last in the frame (tested without a device).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerDesc {
    /// Cursor top-left position in logical screen pixels (floored to integer logical pixels, matching classic
    /// `mouse_frame.rs`).
    pub position: [f32; 2],
    /// Cursor size in logical screen pixels (normally `[32.0, 32.0]`).
    pub size: [f32; 2],
    /// Primary pointer sprite texture (blue-keyed RGBA).
    pub texture: TextureId,
    /// Optional shift-mode overlay sprite drawn directly on top of `texture` at the same position.
    pub overlay: Option<TextureId>,
}

impl PointerDesc {
    /// Logical destination rectangle of the pointer sprite (floored origin, matching classic `save_under`/`draw`).
    pub fn rect(&self) -> Rect {
        Rect::new(self.position[0].floor(), self.position[1].floor(), self.size[0], self.size[1])
    }

    /// Six clip-space vertices `[x, y, u, v]` (two triangles) for this pointer sprite on a target of `logical` pixels.
    pub fn quad_vertices(&self, logical: (u32, u32)) -> [[f32; 4]; 6] {
        let r = self.rect();
        let tl = screen_to_clip(r.x, r.y, logical);
        let tr = screen_to_clip(r.x + r.w, r.y, logical);
        let bl = screen_to_clip(r.x, r.y + r.h, logical);
        let br = screen_to_clip(r.x + r.w, r.y + r.h, logical);
        [
            [tl[0], tl[1], 0.0, 0.0],
            [tr[0], tr[1], 1.0, 0.0],
            [bl[0], bl[1], 0.0, 1.0],
            [bl[0], bl[1], 0.0, 1.0],
            [tr[0], tr[1], 1.0, 0.0],
            [br[0], br[1], 1.0, 1.0],
        ]
    }
}

/// GPU pass for `Pass::Pointer` (R3.9).
#[derive(Default)]
pub struct PointerPass {
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    sampler: Option<wgpu::Sampler>,
}

impl PointerPass {
    fn ensure_resources(&mut self, device: &wgpu::Device) {
        if self.layout.is_none() {
            let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pointer texture bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("pointer pipeline layout"),
                bind_group_layouts: &[&bgl],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("pointer shader"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            self.layout = Some((bgl, pl, module));
        }
        if self.sampler.is_none() {
            self.sampler = Some(device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("pointer nearest"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            }));
        }
    }

    fn pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&format) {
            return p.clone();
        }
        let (_, pl, module) = self.layout.as_ref().expect("resources initialized");
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pointer pipeline"),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(format, pipeline.clone());
        pipeline
    }

    /// Draws the pointer sprite (and optional shift-mode overlay) over the colour target; returns the draw count.
    pub fn draw(&mut self, pointer: &PointerDesc, textures: &mut Textures, targets: &FrameTargets<'_>) -> u64 {
        self.ensure_resources(targets.device);
        let pipeline = self.pipeline(targets.device, targets.color_format);
        let verts = pointer.quad_vertices(targets.logical);
        let bytes: Vec<u8> = verts.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let vb = targets.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pointer vb"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let (bgl, _, _) = self.layout.as_ref().expect("resources initialized");
        let smp = self.sampler.as_ref().expect("sampler initialized");
        let mut bind_groups = Vec::with_capacity(2);
        for tex_id in std::iter::once(pointer.texture).chain(pointer.overlay) {
            if let Some(view) = textures.view(targets.device, targets.queue, tex_id) {
                bind_groups.push(targets.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("pointer bg"),
                    layout: bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(smp) },
                    ],
                }));
            }
        }
        if bind_groups.is_empty() {
            return 0;
        }
        let mut encoder = targets.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pointer"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: targets.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_vertex_buffer(0, vb.slice(..));
            for bg in &bind_groups {
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..6, 0..1);
            }
        }
        targets.queue.submit(Some(encoder.finish()));
        bind_groups.len() as u64
    }
}
