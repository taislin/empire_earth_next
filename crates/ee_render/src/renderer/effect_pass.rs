//! The effects quad-batch pass (R3.6) on the device: draws camera-facing additive sprites, ground sprites, ground
//! quads, blended sprites, and upright strips/ribbons recorded in [`super::effects::EffectDraws`].
//!
//! 3D effect models are drawn in submission order through [`super::model_pass::ModelPass`], while quad batches use
//! this lean pass (no skeletal frame-blending or directional light loop; vertex-coloured quads with ambient scaling,
//! texture stage ops, colour keying, alpha test, linear vertex fog, additive or alpha blending, and D3D7 pixel
//! centres).

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use super::effects::{batch_uniform_words, quad_indices, EffectDraws, EFFECT_VERTEX_BYTES};
use super::model_pass::{blend_factors, compare_function, cull_face};
use super::models::{AddressMode, Blend, Compare};
use super::sky::scaled_viewport;
use super::targets::{FrameTargets, DEPTH_FORMAT};
use super::terrain::TerrainSampler;
use super::textures::Textures;

const SHADER: &str = r#"
struct Batch {
    camera_inverse: mat4x4<f32>,
    camera_to_clip: mat4x4<f32>,
    pixel: vec4<f32>,      // dx, dy, lod_bias, 0
    ambient: vec4<f32>,    // r, g, b, lit
    fog: vec4<f32>,        // start, end, on, 0
    fog_color: vec4<f32>,  // r, g, b, 0
    modes: vec4<u32>,      // color_key, alpha_test_func, alpha_ref_bits, stage_flags
};
@group(0) @binding(0) var<uniform> b: Batch;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) color: u32,
    @location(2) uv: vec2<f32>,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) fog: f32,
};

@vertex
fn vs(v: In) -> Out {
    let camera = b.camera_inverse * vec4<f32>(v.position, 1.0);
    var clip = b.camera_to_clip * vec4<f32>(camera.xyz, 1.0);
    clip.x = clip.x + b.pixel.x * clip.w;
    clip.y = clip.y - b.pixel.y * clip.w;
    // the ARGB dword's bytes are B, G, R, A
    let col = unpack4x8unorm(v.color).zyxw;
    var color = col;
    if (b.ambient.w != 0.0) {
        color = vec4<f32>(clamp(col.rgb * b.ambient.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), col.a);
    }
    var fog = 1.0;
    if (b.fog.z != 0.0) {
        fog = clamp((b.fog.y - camera.y) / max(b.fog.y - b.fog.x, 1e-6), 0.0, 1.0);
    }
    return Out(clip, color, v.uv, fog);
}

fn passes(func: u32, a: f32, r: f32) -> bool {
    switch func {
        case 1u: { return false; }
        case 2u: { return a < r; }
        case 3u: { return a == r; }
        case 4u: { return a <= r; }
        case 5u: { return a > r; }
        case 6u: { return a != r; }
        case 7u: { return a >= r; }
        default: { return true; }
    }
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let t = textureSampleBias(tex, smp, in.uv, b.pixel.z);
    let stage_flags = b.modes.w;
    let color_mode = stage_flags & 3u;
    let alpha_mode = (stage_flags >> 2u) & 3u;
    let textured = (stage_flags >> 4u) & 1u;
    var rgb = t.rgb * in.color.rgb;
    if (color_mode == 1u) {
        rgb = in.color.rgb;
    } else if (color_mode == 2u) {
        rgb = t.rgb;
    }
    var a = t.a * in.color.a;
    if (alpha_mode == 1u) {
        a = in.color.a;
    } else if (alpha_mode == 2u) {
        a = t.a;
    }
    if (textured != 0u && b.modes.x != 0u && t.a == 0.0) {
        discard;
    }
    if (b.modes.y != 0u && !passes(b.modes.y, round(a * 255.0), bitcast<f32>(b.modes.z))) {
        discard;
    }
    return vec4<f32>(mix(b.fog_color.rgb, rgb, in.fog), a);
}
"#;

type PipelineKey = (wgpu::TextureFormat, Blend, Option<Compare>, bool, u32);

/// The effects quad-batch pass: pipelines, layouts, samplers, and a shared quad index buffer.
#[derive(Default)]
pub struct EffectPass {
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    samplers: HashMap<(bool, u16, AddressMode), wgpu::Sampler>,
    index_buffer: Option<(u32, wgpu::Buffer)>,
    white: Option<wgpu::TextureView>,
}

impl EffectPass {
    fn layout(
        &mut self,
        device: &wgpu::Device,
    ) -> &(wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule) {
        self.layout.get_or_insert_with(|| {
            let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            };
            let batch = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer effects batch"),
                entries: &[entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                )],
            });
            let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer effects material"),
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                ],
            });
            let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("renderer effects"),
                bind_group_layouts: &[&batch, &material],
                push_constant_ranges: &[],
            });
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("renderer effects"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            (batch, material, pipeline, shader)
        })
    }

    fn pipeline(&mut self, device: &wgpu::Device, key: PipelineKey) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&key) {
            return p.clone();
        }
        let (format, blend, depth_test, depth_write, culling) = key;
        self.layout(device);
        let (_, _, layout, shader) = self.layout.as_ref().expect("the layout");
        let (src_factor, dst_factor) = blend_factors(blend);
        let blending = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
        let attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 12, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 16, shader_location: 2 },
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("renderer effects"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: EFFECT_VERTEX_BYTES,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState { color: blending, alpha: blending }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull_face(culling),
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: depth_write,
                depth_compare: depth_test.map_or(wgpu::CompareFunction::Always, compare_function),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(key, pipeline.clone());
        pipeline
    }

    fn sampler(&mut self, device: &wgpu::Device, s: TerrainSampler, mode: AddressMode) -> wgpu::Sampler {
        let key = (s.mip_linear, s.anisotropy, mode);
        if let Some(got) = self.samplers.get(&key) {
            return got.clone();
        }
        let mip = if s.mip_linear { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
        let address = match mode {
            AddressMode::Wrap => wgpu::AddressMode::Repeat,
            AddressMode::Clamp => wgpu::AddressMode::ClampToEdge,
            AddressMode::Mirror => wgpu::AddressMode::MirrorRepeat,
        };
        let made = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("renderer effects"),
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: mip,
            anisotropy_clamp: s.anisotropy.max(1),
            ..wgpu::SamplerDescriptor::default()
        });
        self.samplers.insert(key, made.clone());
        made
    }

    fn indices(&mut self, device: &wgpu::Device, quads: u32) -> wgpu::Buffer {
        let needed = quads.max(0x200);
        if let Some((cap, buf)) = &self.index_buffer {
            if *cap >= needed {
                return buf.clone();
            }
        }
        let bytes: Vec<u8> = quad_indices(needed).into_iter().flat_map(|i| i.to_le_bytes()).collect();
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("renderer effects indices"),
            contents: &bytes,
            usage: wgpu::BufferUsages::INDEX,
        });
        self.index_buffer = Some((needed, buf.clone()));
        buf
    }

    /// Draws the quad batches named by `batch_indices` from `draws` into `targets`.
    pub fn draw_batches(
        &mut self,
        draws: &EffectDraws,
        batch_indices: &[usize],
        textures: &mut Textures,
        targets: &FrameTargets<'_>,
    ) -> u64 {
        if batch_indices.is_empty() || draws.quad_vertices.is_empty() {
            return 0;
        }
        let (device, queue) = (targets.device, targets.queue);
        let Some(depth) = targets.depth else { return 0 };
        let Some([x, y, w, h]) = scaled_viewport(draws.models.viewport, targets.logical, targets.physical) else {
            return 0;
        };
        let max_quads = batch_indices.iter().map(|&i| draws.batches[i].quad_count).max().unwrap_or(0);
        if max_quads == 0 {
            return 0;
        }
        let index_buf = self.indices(device, max_quads);
        let white = self.white.get_or_insert_with(|| super::textures::white(device, queue)).clone();
        let vbytes: Vec<u8> = draws.quad_vertices.iter().flat_map(|v| v.gpu()).flat_map(|w| w.to_le_bytes()).collect();
        let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("renderer effects vertices"),
            contents: &vbytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let pipelines: Vec<wgpu::RenderPipeline> = batch_indices
            .iter()
            .map(|&i| {
                let s = &draws.models.states[draws.batches[i].state as usize];
                self.pipeline(device, (targets.color_format, s.blend, s.depth.test, s.depth.write, s.culling))
            })
            .collect();
        let mut samplers_by_mode: HashMap<AddressMode, wgpu::Sampler> = HashMap::new();
        for &i in batch_indices {
            let mode = draws.batches[i].address_mode;
            samplers_by_mode.entry(mode).or_insert_with(|| self.sampler(device, draws.sampler, mode));
        }
        let (batch_layout, material_layout, _, _) = self.layout.as_ref().expect("the layout");
        let batch_groups: Vec<wgpu::BindGroup> = batch_indices
            .iter()
            .map(|&i| {
                let b = &draws.batches[i];
                let s = &draws.models.states[b.state as usize];
                let words = batch_uniform_words(
                    &draws.models.camera_inverse,
                    &draws.models.camera_to_clip,
                    draws.models.viewport,
                    s,
                    b,
                );
                let bytes: Vec<u8> = words.into_iter().flat_map(|w| w.to_le_bytes()).collect();
                let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("renderer effects batch"),
                    contents: &bytes,
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("renderer effects batch"),
                    layout: batch_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
                })
            })
            .collect();
        let mut mat_groups: HashMap<(Option<super::textures::TextureId>, AddressMode), wgpu::BindGroup> =
            HashMap::new();
        for &i in batch_indices {
            let b = &draws.batches[i];
            mat_groups.entry((b.texture, b.address_mode)).or_insert_with(|| {
                let view = b.texture.and_then(|id| textures.view(device, queue, id).cloned()).unwrap_or(white.clone());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("renderer effects material"),
                    layout: material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&samplers_by_mode[&b.address_mode]),
                        },
                    ],
                })
            });
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut calls = 0;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("renderer effects"),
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
            pass.set_index_buffer(index_buf.slice(..), wgpu::IndexFormat::Uint16);
            for ((&i, pipeline), bgroup) in batch_indices.iter().zip(&pipelines).zip(&batch_groups) {
                let b = &draws.batches[i];
                let (near, far) = draws.models.states[b.state as usize].depth.range;
                pass.set_viewport(x, y, w, h, near.clamp(0.0, 1.0), far.clamp(0.0, 1.0));
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bgroup, &[]);
                pass.set_bind_group(1, &mat_groups[&(b.texture, b.address_mode)], &[]);
                let byte_offset = u64::from(b.vertex_start) * EFFECT_VERTEX_BYTES;
                pass.set_vertex_buffer(0, vertex_buf.slice(byte_offset..));
                pass.draw_indexed(0..b.quad_count * 6, 0, 0..1);
                calls += 1;
            }
        }
        queue.submit(Some(encoder.finish()));
        calls
    }
}
