//! The sky pass (R3.1): the sky dome or, on a space map, the star boxes, and the cloud layer, drawn first, behind
//! everything (depth 1, tested, not written), as the classic `RenderScene`'s sky part drew them.
//!
//! The description ([`SkyDraw`]) is built on the CPU: the meshes' world-space vertices with their colours as the
//! classic models stored them (8 bits a channel), the camera's world-to-clip matrix (the view with y and z swapped,
//! the projection at the sky's rear clipping distance 20000), the 3D view's rectangle, and the two ambient colours
//! the classic path lit them with (white or the clouds' colour, times the light fade, 8 bits a channel). The pass
//! has the few states the sky needs: no culling, depth test LESS_EQUAL without writes over the depth range 1..1,
//! opaque (the dome, the outer stars) or alpha-blended (the clouds, the inner stars), the texture modulated by the
//! lit vertex colour, and Direct3D 7's pixel centres (half a pixel right and down).

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use super::targets::{FrameTargets, DEPTH_FORMAT};
use super::textures::{TextureId, Textures};

/// One sky vertex: a world point, its colour as the classic vertex stored it (R, G, B, A bytes), its texture
/// coordinate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyVertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

/// How a sky mesh lands on the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkyBlend {
    /// written over what is there (ONE, ZERO)
    Opaque,
    /// blended by its alpha (SRC_ALPHA, INV_SRC_ALPHA)
    Alpha,
}

/// Which ambient colour lights a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyLight {
    /// white times the light fade (`SetWhiteLighting`): the dome, the stars
    White,
    /// the clouds' colour times the light fade (the cloud lighting)
    Cloud,
}

/// One mesh of the sky, drawn in the order of [`SkyDraw::meshes`].
#[derive(Clone, Debug, PartialEq)]
pub struct SkyMesh {
    pub vertices: Vec<SkyVertex>,
    pub indices: Vec<u16>,
    pub texture: Option<TextureId>,
    pub blend: SkyBlend,
    pub light: SkyLight,
}

/// The frame's sky.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyDraw {
    pub meshes: Vec<SkyMesh>,
    /// world to clip space, as rows (`m[row][column]`, column vectors: clip = m * (x, y, z, 1))
    pub world_to_clip: [[f32; 4]; 4],
    /// the 3D view's rectangle in the game's pixels: x, y, width, height (whole pixels)
    pub viewport: [u32; 4],
    /// the ambient colours (R, G, B bytes) of [`SkyLight::White`] and [`SkyLight::Cloud`]
    pub white: [u8; 3],
    pub cloud: [u8; 3],
}

/// An ambient colour as the device got it: each channel `lrintf(c * 255)` (kept in 0..255).
pub fn ambient_bytes(color: [f32; 3]) -> [u8; 3] {
    color.map(|c| (c * 255.0).round_ties_even().clamp(0.0, 255.0) as u8)
}

impl SkyDraw {
    /// The meshes, the camera and lights not yet placed (the scene places them: no view, nothing drawn).
    pub fn new(meshes: Vec<SkyMesh>) -> SkyDraw {
        SkyDraw { meshes, world_to_clip: [[0.0; 4]; 4], viewport: [0; 4], white: [0; 3], cloud: [0; 3] }
    }

    /// The ambient colour lighting a mesh, 0..1.
    pub fn ambient(&self, light: SkyLight) -> [f32; 3] {
        let bytes = match light {
            SkyLight::White => self.white,
            SkyLight::Cloud => self.cloud,
        };
        bytes.map(|b| f32::from(b) / 255.0)
    }

    /// A mesh's vertices as the GPU reads them: position, the lit colour (the vertex colour times the ambient,
    /// clamped; its own alpha) and the texture coordinate, 9 floats each.
    pub fn gpu_vertices(&self, mesh: &SkyMesh) -> Vec<[f32; 9]> {
        let ambient = self.ambient(mesh.light);
        mesh.vertices
            .iter()
            .map(|v| {
                let c = |i: usize| (f32::from(v.color[i]) / 255.0 * ambient[i]).clamp(0.0, 1.0);
                let [x, y, z] = v.position;
                [x, y, z, c(0), c(1), c(2), f32::from(v.color[3]) / 255.0, v.uv[0], v.uv[1]]
            })
            .collect()
    }

    /// The uniform block: the world-to-clip matrix (column-major, as WGSL reads it) and the half-pixel shift.
    pub fn uniforms(&self) -> [f32; 20] {
        let mut out = [0.0f32; 20];
        for column in 0..4 {
            for row in 0..4 {
                out[column * 4 + row] = self.world_to_clip[row][column];
            }
        }
        let [_, _, w, h] = self.viewport;
        out[16] = if w != 0 { 1.0 / w as f32 } else { 0.0 };
        out[17] = if h != 0 { 1.0 / h as f32 } else { 0.0 };
        out
    }
}

/// `round_rect` then each edge floored: the 3D view's rectangle (left, top, right, bottom) as whole pixels.
pub fn viewport_pixels(rect: [f32; 4]) -> [u32; 4] {
    let r = rect.map(|v| (v + 0.5).floor());
    let edge = |v: f32| v.max(0.0) as u32;
    [edge(r[0]), edge(r[1]), edge(r[2] - r[0]), edge(r[3] - r[1])]
}

/// The viewport in texels of a target `physical` texels for `logical` game pixels (the render scale), cut to it.
pub fn scaled_viewport(viewport: [u32; 4], logical: (u32, u32), physical: (u32, u32)) -> Option<[f32; 4]> {
    let [x, y, w, h] = viewport.map(|v| v as f32);
    let (lw, lh) = (logical.0.max(1) as f32, logical.1.max(1) as f32);
    let w = w.min(lw - x);
    let h = h.min(lh - y);
    let scale = physical.0 as f32 / lw;
    let (x, y) = (x * scale, y * scale);
    let w = (w * scale).min(physical.0 as f32 - x);
    let h = (h * scale).min(physical.1 as f32 - y);
    (w > 0.0 && h > 0.0).then_some([x, y, w, h])
}

const SHADER: &str = r#"
struct Sky { world_to_clip: mat4x4<f32>, pixel: vec4<f32> };
@group(0) @binding(0) var<uniform> sky: Sky;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vs(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) uv: vec2<f32>) -> Out {
    var clip = sky.world_to_clip * vec4<f32>(position, 1.0);
    // Direct3D 7's pixel centres: half a pixel right and down
    clip.x = clip.x + sky.pixel.x * clip.w;
    clip.y = clip.y - sky.pixel.y * clip.w;
    var out: Out;
    out.position = clip;
    out.color = color;
    out.uv = uv;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, smp, in.uv) * in.color;
}
"#;

/// The sky pass: its pipelines by target format and blend, the sampler, the white texture.
#[derive(Default)]
pub struct SkyPass {
    pipelines: HashMap<(wgpu::TextureFormat, SkyBlend), wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    samplers: HashMap<bool, wgpu::Sampler>,
    white: Option<wgpu::TextureView>,
}

impl SkyPass {
    fn layout(&mut self, device: &wgpu::Device) -> &(wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule) {
        self.layout.get_or_insert_with(|| {
            let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            };
            let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer sky"),
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(
                        1,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                ],
            });
            let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("renderer sky"),
                bind_group_layouts: &[&group],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("renderer sky"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            (group, pipeline, module)
        })
    }

    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        blend: SkyBlend,
    ) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&(format, blend)) {
            return p.clone();
        }
        let (_, layout, module) = self.layout(device);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("renderer sky"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 36,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2],
                }],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(match blend {
                        SkyBlend::Opaque => wgpu::BlendState::REPLACE,
                        SkyBlend::Alpha => wgpu::BlendState::ALPHA_BLENDING,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert((format, blend), pipeline.clone());
        pipeline
    }

    fn sampler(&mut self, device: &wgpu::Device, mip_maps: bool) -> wgpu::Sampler {
        self.samplers
            .entry(mip_maps)
            .or_insert_with(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("renderer sky"),
                    address_mode_u: wgpu::AddressMode::Repeat,
                    address_mode_v: wgpu::AddressMode::Repeat,
                    address_mode_w: wgpu::AddressMode::Repeat,
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: if mip_maps { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest },
                    ..Default::default()
                })
            })
            .clone()
    }

    /// Draws the sky into the targets (behind what is there: depth 1, tested); the number of draw calls.
    pub fn draw(&mut self, sky: &SkyDraw, textures: &mut Textures, targets: &FrameTargets<'_>) -> u64 {
        let Some(depth) = targets.depth else { return 0 };
        let Some([x, y, w, h]) = scaled_viewport(sky.viewport, targets.logical, targets.physical) else { return 0 };
        let device = targets.device;
        let uniform_bytes: Vec<u8> = sky.uniforms().iter().flat_map(|v| v.to_le_bytes()).collect();
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("renderer sky"),
            contents: &uniform_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        if self.white.is_none() {
            self.white = Some(super::textures::white(device, targets.queue));
        }
        // each mesh's pipeline, buffers and bind group, made before the pass
        let mut draws = Vec::new();
        for mesh in sky.meshes.iter().filter(|m| !m.indices.is_empty()) {
            let pipeline = self.pipeline(device, targets.color_format, mesh.blend);
            let mip_maps = mesh.texture.is_some_and(|t| textures.mip_mapped(t));
            let sampler = self.sampler(device, mip_maps);
            let view = match mesh.texture.and_then(|t| textures.view(device, targets.queue, t)) {
                Some(view) => view.clone(),
                None => self.white.clone().expect("the white texture"),
            };
            let (group_layout, _, _) = self.layout(device);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("renderer sky"),
                layout: group_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            let vertices: Vec<u8> = sky.gpu_vertices(mesh).iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
            let mut indices: Vec<u8> = mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
            indices.resize(indices.len().next_multiple_of(4), 0);
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("renderer sky"),
                contents: &vertices,
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("renderer sky"),
                contents: &indices,
                usage: wgpu::BufferUsages::INDEX,
            });
            draws.push((pipeline, group, vertex_buffer, index_buffer, mesh.indices.len() as u32));
        }
        if draws.is_empty() {
            return 0;
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("renderer sky"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: targets.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            // the sky lies at the far plane: the depth range 1..1
            pass.set_viewport(x, y, w, h, 1.0, 1.0);
            for (pipeline, group, vertex_buffer, index_buffer, count) in &draws {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..*count, 0, 0..1);
            }
        }
        targets.queue.submit(Some(encoder.finish()));
        draws.len() as u64
    }
}
