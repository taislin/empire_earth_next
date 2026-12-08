//! In-world 2D GPU pass (R3.7): renders [`super::world2d::World2dDraws`] (bars, placement lines, selection box,
//! and floating in-world labels) into the frame's colour and depth targets.

use std::collections::HashMap;

use ee_base::plat_ui::font::{create_font, draw_into, PlatFont, PlatFontRegisterBuiltIn};
use wgpu::util::DeviceExt;

use super::frame::{Rect, Rgba};
use super::sky::scaled_viewport;
use super::targets::{FrameTargets, DEPTH_FORMAT};
use super::textures::Textures;
use super::world2d::{
    build_line_vertices, build_quad_vertices, build_textured_quad, scissor_rect, World2dAlign, World2dDraws,
    World2dLabel, World2dLine, World2dQuad, World2dVertex, WORLD2D_VERTEX_BYTES,
};

const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;

struct In {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs(v: In) -> Out {
    return Out(vec4<f32>(v.position, 0.0, 1.0), v.uv, v.color);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, smp, in.uv) * in.color;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum BlendKind {
    Opaque,
    Alpha,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum DepthKind {
    None,
    TestZeroLess,
}

type PipelineKey = (wgpu::TextureFormat, wgpu::PrimitiveTopology, BlendKind, DepthKind);

/// GPU pass for in-world 2D primitives (R3.7).
#[derive(Default)]
pub struct World2dPass {
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    white: Option<wgpu::TextureView>,
    sampler_repeat: Option<wgpu::Sampler>,
    sampler_clamp: Option<wgpu::Sampler>,
    fonts: HashMap<(i32, bool), Option<Box<PlatFont>>>,
    fonts_registered: bool,
}

impl World2dPass {
    fn ensure_resources(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.layout.is_none() {
            let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("world2d texture bgl"),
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
                label: Some("world2d pipeline layout"),
                bind_group_layouts: &[&bgl],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("world2d shader"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            self.layout = Some((bgl, pl, module));
        }
        if self.white.is_none() {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("world2d white"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                tex.as_image_copy(),
                &[255, 255, 255, 255],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
            self.white = Some(tex.create_view(&wgpu::TextureViewDescriptor::default()));
        }
        if self.sampler_repeat.is_none() {
            self.sampler_repeat = Some(device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("world2d repeat"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            }));
        }
        if self.sampler_clamp.is_none() {
            self.sampler_clamp = Some(device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("world2d clamp"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            }));
        }
    }

    fn pipeline(&mut self, device: &wgpu::Device, key: PipelineKey) -> wgpu::RenderPipeline {
        let (format, topology, blend, depth) = key;
        if let Some(p) = self.pipelines.get(&key) {
            return p.clone();
        }
        let (_, pl, module) = self.layout.as_ref().expect("resources initialized");
        let blend_state = match blend {
            BlendKind::Opaque => wgpu::BlendState::REPLACE,
            BlendKind::Alpha => wgpu::BlendState::ALPHA_BLENDING,
        };
        let depth_stencil = match depth {
            DepthKind::None => None,
            DepthKind::TestZeroLess => Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world2d pipeline"),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: WORLD2D_VERTEX_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4,
                    ],
                }],
            },
            primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
            depth_stencil,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend_state),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(key, pipeline.clone());
        pipeline
    }

    fn bind_group(&self, device: &wgpu::Device, view: &wgpu::TextureView, repeat: bool) -> wgpu::BindGroup {
        let (bgl, _, _) = self.layout.as_ref().expect("resources initialized");
        let smp = if repeat {
            self.sampler_repeat.as_ref().expect("sampler initialized")
        } else {
            self.sampler_clamp.as_ref().expect("sampler initialized")
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world2d bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(smp) },
            ],
        })
    }

    fn font(&mut self, height: i32, bold: bool) -> Option<&PlatFont> {
        if !self.fonts_registered {
            let _ = PlatFontRegisterBuiltIn();
            self.fonts_registered = true;
        }
        let h = height.max(6);
        self.fonts
            .entry((h, bold))
            .or_insert_with(|| {
                create_font(b"Tahoma", h, bold, false, false, true)
                    .or_else(|| create_font(b"Arial", h, bold, false, false, true))
            })
            .as_deref()
    }

    /// Draws all recorded in-world 2D primitives; returns the number of GPU draw calls submitted.
    pub fn draw(&mut self, draws: &World2dDraws, textures: &mut Textures, targets: &FrameTargets<'_>) -> u64 {
        if draws.is_empty() {
            return 0;
        }
        self.ensure_resources(targets.device, targets.queue);
        let mut calls = 0u64;
        if !draws.quads.is_empty() {
            calls += self.draw_quads(&draws.quads, draws.viewport, targets);
        }
        if !draws.lines.is_empty() {
            calls += self.draw_lines(&draws.lines, draws.viewport, textures, targets);
        }
        if !draws.labels.is_empty() {
            calls += self.draw_labels(&draws.labels, targets);
        }
        calls
    }

    fn draw_quads(&mut self, quads: &[World2dQuad], viewport: Option<[u32; 4]>, targets: &FrameTargets<'_>) -> u64 {
        let mut calls = 0u64;
        let mut i = 0;
        while i < quads.len() {
            let depth_zero = quads[i].depth_test_zero && targets.depth.is_some();
            let mut j = i + 1;
            while j < quads.len() && (quads[j].depth_test_zero && targets.depth.is_some()) == depth_zero {
                j += 1;
            }
            let (coord_size, phys_vp) = if depth_zero {
                let vp = viewport.unwrap_or([0, 0, targets.logical.0, targets.logical.1]);
                let Some(scaled) = scaled_viewport(vp, targets.logical, targets.physical) else {
                    i = j;
                    continue;
                };
                ((vp[2], vp[3]), Some(scaled))
            } else {
                (targets.logical, None)
            };
            let (verts, indices) = build_quad_vertices(&quads[i..j], coord_size);
            if !verts.is_empty() && !indices.is_empty() {
                let depth_kind = if depth_zero { DepthKind::TestZeroLess } else { DepthKind::None };
                let pipeline = self.pipeline(
                    targets.device,
                    (targets.color_format, wgpu::PrimitiveTopology::TriangleList, BlendKind::Opaque, depth_kind),
                );
                let white = self.white.as_ref().expect("white initialized");
                let bg = self.bind_group(targets.device, white, false);
                let vb = vertex_buffer(targets.device, "world2d quads vb", &verts);
                let ib_bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
                let ib = targets.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("world2d quads ib"),
                    contents: &ib_bytes,
                    usage: wgpu::BufferUsages::INDEX,
                });
                let mut encoder = targets.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                {
                    let depth_attachment = depth_zero.then(|| depth_load(targets.depth.expect("checked")));
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("world2d quads"),
                        color_attachments: &[Some(color_load(targets.color))],
                        depth_stencil_attachment: depth_attachment,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    if let Some([vx, vy, vw, vh]) = phys_vp {
                        pass.set_viewport(vx, vy, vw, vh, 0.0, 0.0);
                    }
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &bg, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
                }
                targets.queue.submit(Some(encoder.finish()));
                calls += 1;
            }
            i = j;
        }
        calls
    }

    fn draw_lines(
        &mut self,
        lines: &[World2dLine],
        viewport: Option<[u32; 4]>,
        textures: &mut Textures,
        targets: &FrameTargets<'_>,
    ) -> u64 {
        let mut calls = 0u64;
        let mut i = 0;
        while i < lines.len() {
            let depth_zero = lines[i].depth_test_zero && targets.depth.is_some();
            let tex = lines[i].texture;
            let mut j = i + 1;
            while j < lines.len()
                && (lines[j].depth_test_zero && targets.depth.is_some()) == depth_zero
                && lines[j].texture == tex
            {
                j += 1;
            }
            let (coord_size, phys_vp) = if depth_zero {
                let vp = viewport.unwrap_or([0, 0, targets.logical.0, targets.logical.1]);
                let Some(scaled) = scaled_viewport(vp, targets.logical, targets.physical) else {
                    i = j;
                    continue;
                };
                ((vp[2], vp[3]), Some(scaled))
            } else {
                (targets.logical, None)
            };
            let verts = build_line_vertices(&lines[i..j], coord_size);
            if !verts.is_empty() {
                let depth_kind = if depth_zero { DepthKind::TestZeroLess } else { DepthKind::None };
                let pipeline = self.pipeline(
                    targets.device,
                    (targets.color_format, wgpu::PrimitiveTopology::LineList, BlendKind::Opaque, depth_kind),
                );
                let view_owned = tex.and_then(|id| textures.view(targets.device, targets.queue, id));
                let view = view_owned.unwrap_or_else(|| self.white.as_ref().expect("white initialized"));
                let bg = self.bind_group(targets.device, view, tex.is_some());
                let vb = vertex_buffer(targets.device, "world2d lines vb", &verts);
                let mut encoder = targets.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                {
                    let depth_attachment = depth_zero.then(|| depth_load(targets.depth.expect("checked")));
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("world2d lines"),
                        color_attachments: &[Some(color_load(targets.color))],
                        depth_stencil_attachment: depth_attachment,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    if let Some([vx, vy, vw, vh]) = phys_vp {
                        pass.set_viewport(vx, vy, vw, vh, 0.0, 0.0);
                    }
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &bg, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.draw(0..verts.len() as u32, 0..1);
                }
                targets.queue.submit(Some(encoder.finish()));
                calls += 1;
            }
            i = j;
        }
        calls
    }

    fn draw_labels(&mut self, labels: &[World2dLabel], targets: &FrameTargets<'_>) -> u64 {
        let pipeline = self.pipeline(
            targets.device,
            (targets.color_format, wgpu::PrimitiveTopology::TriangleList, BlendKind::Alpha, DepthKind::None),
        );
        let mut calls = 0u64;
        for label in labels {
            let Some((rect, width, height, rgba)) = self.rasterize_label(label) else { continue };
            let tex = targets.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("world2d label"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            targets.queue.write_texture(
                tex.as_image_copy(),
                &rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self.bind_group(targets.device, &view, false);
            let verts = build_textured_quad(rect, targets.logical);
            let vb = vertex_buffer(targets.device, "world2d label vb", &verts);
            let clips: Vec<[u32; 4]> = if label.clips.is_empty() {
                vec![[0, 0, targets.physical.0, targets.physical.1]]
            } else {
                label.clips.iter().filter_map(|&c| scissor_rect(c, targets.logical, targets.physical)).collect()
            };
            if clips.is_empty() {
                continue;
            }
            let mut encoder = targets.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("world2d label"),
                    color_attachments: &[Some(color_load(targets.color))],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                for [sx, sy, sw, sh] in clips {
                    pass.set_scissor_rect(sx, sy, sw, sh);
                    pass.draw(0..6, 0..1);
                    calls += 1;
                }
            }
            targets.queue.submit(Some(encoder.finish()));
        }
        calls
    }

    fn rasterize_label(&mut self, label: &World2dLabel) -> Option<(Rect, u32, u32, Vec<u8>)> {
        let font = self.font(label.font_height, label.bold)?;
        let bytes = label.text.as_bytes();
        let text_w = font.measure(bytes).max(1);
        let text_h = font.metrics().height.max(1);
        let pad = 2i32;
        let width = (text_w + pad * 2 + i32::from(label.shadow)) as u32;
        let height = (text_h + pad * 2 + i32::from(label.shadow)) as u32;
        let aligned_x = match label.align {
            World2dAlign::Left => label.x,
            World2dAlign::Center => label.x - (text_w / 2) as f32,
            World2dAlign::Right => label.x - text_w as f32,
        };
        let origin_x = aligned_x.trunc() - pad as f32;
        let origin_y = label.y.trunc() - pad as f32;
        let pitch = (width * 4) as usize;
        let mut bgra = vec![0u8; pitch * height as usize];
        if label.shadow {
            draw_into(
                font,
                bytes,
                pad + 1,
                pad + 1,
                0x0000_0000,
                false,
                0,
                None,
                &mut bgra,
                pitch,
                width as i32,
                height as i32,
                0,
            );
        }
        draw_into(
            font,
            bytes,
            pad,
            pad,
            rgba_to_rgb24(label.color),
            false,
            0,
            None,
            &mut bgra,
            pitch,
            width as i32,
            height as i32,
            0,
        );
        // Convert BGRA -> RGBA8 (straight alpha).
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        Some((Rect::new(origin_x, origin_y, width as f32, height as f32), width, height, bgra))
    }
}

fn rgba_to_rgb24(c: Rgba) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8 as u32;
    (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
}

fn vertex_buffer(device: &wgpu::Device, label: &str, vertices: &[World2dVertex]) -> wgpu::Buffer {
    let mut bytes = Vec::with_capacity(vertices.len() * WORLD2D_VERTEX_BYTES);
    for v in vertices {
        v.write_bytes(&mut bytes);
    }
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &bytes,
        usage: wgpu::BufferUsages::VERTEX,
    })
}

fn color_load<'a>(view: &'a wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'a> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
    }
}

fn depth_load<'a>(view: &'a wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'a> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
        stencil_ops: None,
    }
}
