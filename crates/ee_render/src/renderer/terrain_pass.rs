//! The terrain pass (R3.2) on the device: the points texture (each map point's height and lit colour, uploaded by
//! chunk when new or changed), the window texture (the fog of war's visibility, the underwater ripple and the
//! water's wave of the visible points, per frame), and the frame's corners, drawn material by material. The water
//! (R3.3) is drawn later in the frame (`Pass::Water`) by the same pass over the same textures.
//!
//! Its states are the classic terrain draw's: alpha blending (source alpha, one minus source alpha, for colour and
//! alpha alike, as Direct3D 7 blends), depth LESS_EQUAL with writes over the view's depth range 0..1, no culling,
//! the texture modulating the corner colour (colour and alpha), linear vertex fog over the view's depth, and
//! Direct3D 7's pixel centres. The corner colour is made as the classic vertex's bytes (`lrintf(c * 255)`). The
//! water's are the same but for the depth: tested, not written (`EEROWater::RenderScene`'s z test only).

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use super::sky::scaled_viewport;
use super::targets::{FrameTargets, DEPTH_FORMAT};
use super::terrain::{uniforms, PointRect, TerrainDraw, TerrainSampler};
use super::textures::Textures;

const SHADER: &str = r#"
struct Terrain {
    camera_inverse: mat4x4<f32>,
    camera_to_clip: mat4x4<f32>,
    pixel: vec4<f32>,      // 1 / width, 1 / height, MIP bias
    fog: vec4<f32>,        // start, end, on
    fog_color: vec4<f32>,
    water: vec4<f32>,      // the water's lit colour
};
@group(0) @binding(0) var<uniform> u: Terrain;
@group(0) @binding(1) var points: texture_2d<f32>;
@group(0) @binding(2) var window: texture_2d<f32>;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) flags: u32,
    @location(2) visibility_point: vec2<u32>,
    @location(3) alpha: f32,
    @location(4) uv: vec2<f32>,
    @location(5) constant: u32,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) fog: f32,
    @location(3) lod_bias: f32,
};

fn byte(v: f32) -> f32 {
    return clamp(round(v * 255.0), 0.0, 255.0) / 255.0;
}

@vertex
fn vs(in: In) -> Out {
    var p = in.position;
    var color = vec3<f32>(0.0);
    let kind = (in.flags >> 1u) & 3u;
    if ((in.flags & 1u) != 0u) {
        let at = vec2<i32>(i32(p.x), i32(p.y));
        let point = textureLoad(points, at, 0);
        let frame = textureLoad(window, at, 0);
        p.z = select(point.x, frame.y, frame.z != 0.0);
        if ((in.flags & 32u) != 0u) {
            // the water's surface over the point: the wave
            p.z = frame.w;
        }
        if (kind == 0u) {
            color = point.yzw;
        }
    }
    if ((in.flags & 64u) != 0u) {
        color = u.water.rgb;
    }
    if (kind == 2u) {
        color = vec3<f32>(1.0);
    }
    if (kind == 3u) {
        color = unpack4x8unorm(in.constant).xyz;
    }
    var visibility = 1.0;
    if ((in.flags & 8u) != 0u) {
        visibility = textureLoad(window, vec2<i32>(in.visibility_point), 0).x;
    }
    var out: Out;
    if ((in.flags & 16u) != 0u) {
        out.color = vec4<f32>(0.0, 0.0, 0.0, byte(1.0 - visibility));
    } else {
        out.color = vec4<f32>(byte(color.x * visibility), byte(color.y * visibility), byte(color.z * visibility),
                              byte(in.alpha));
    }
    let camera = u.camera_inverse * vec4<f32>(p, 1.0);
    var clip = u.camera_to_clip * vec4<f32>(camera.xyz, 1.0);
    // Direct3D 7's pixel centres: half a pixel right and down
    clip.x = clip.x + u.pixel.x * clip.w;
    clip.y = clip.y - u.pixel.y * clip.w;
    out.position = clip;
    out.uv = in.uv;
    out.fog = 1.0;
    if (u.fog.z != 0.0) {
        // the view's depth is the camera's y
        out.fog = clamp((u.fog.y - camera.y) / max(u.fog.y - u.fog.x, 1e-6), 0.0, 1.0);
    }
    out.lod_bias = select(u.pixel.z, 0.0, (in.flags & 128u) != 0u);
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let c = textureSampleBias(tex, smp, in.uv, in.lod_bias) * in.color;
    return vec4<f32>(mix(u.fog_color.rgb, c.rgb, in.fog), c.a);
}
"#;

/// A texture of the points' kind: RGBA 32-bit floats, read with `textureLoad`.
fn float_texture(device: &wgpu::Device, label: &str, size: (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_rect(queue: &wgpu::Queue, texture: &wgpu::Texture, rect: PointRect, texels: &[[f32; 4]]) {
    if rect.w == 0 || rect.h == 0 || texels.len() != (rect.w * rect.h) as usize {
        return;
    }
    let bytes: Vec<u8> = texels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x: rect.x, y: rect.y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rect.w * 16), rows_per_image: Some(rect.h) },
        wgpu::Extent3d { width: rect.w, height: rect.h, depth_or_array_layers: 1 },
    );
}

/// What a pipeline draws: its depth, blending, and primitive topology states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// the terrain: depth LESS_EQUAL, written
    Terrain,
    /// the highlights: no depth test, not written
    Highlight,
    /// the water: depth LESS_EQUAL, not written
    Water,
    /// editor grid, map grid-run lines, and 3D polylines: LineList, depth LESS (not written), replace blend
    Grid,
}

impl Kind {
    /// Whether it writes depth, and its depth test.
    pub(crate) fn depth(self) -> (bool, wgpu::CompareFunction) {
        match self {
            Kind::Terrain => (true, wgpu::CompareFunction::LessEqual),
            Kind::Highlight => (false, wgpu::CompareFunction::Always),
            Kind::Water => (false, wgpu::CompareFunction::LessEqual),
            Kind::Grid => (false, wgpu::CompareFunction::Less),
        }
    }

    pub(crate) fn topology(self) -> wgpu::PrimitiveTopology {
        match self {
            Kind::Grid => wgpu::PrimitiveTopology::LineList,
            _ => wgpu::PrimitiveTopology::TriangleList,
        }
    }
}

/// The points and window textures of one grid size.
struct Grid {
    size: (u32, u32),
    points: wgpu::Texture,
    window: wgpu::Texture,
}

/// The terrain pass: its pipelines by target format, layouts, samplers, the grid's textures, the white texture.
#[derive(Default)]
pub struct TerrainPass {
    /// by target format and kind
    pipelines: HashMap<(wgpu::TextureFormat, Kind), wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    samplers: HashMap<(bool, u16), wgpu::Sampler>,
    point_sampler: Option<wgpu::Sampler>,
    line_sampler: Option<wgpu::Sampler>,
    grid: Option<Grid>,
    white: Option<wgpu::TextureView>,
}

impl TerrainPass {
    /// Whether the pass's points texture is of `size` (else the next draw makes it again, empty: the description's
    /// point cache must start over).
    pub fn holds(&self, size: (u32, u32)) -> bool {
        self.grid.as_ref().is_some_and(|g| g.size == size)
    }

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
            let float_texture = |filterable| wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            };
            let frame = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer terrain frame"),
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(1, float_texture(false)),
                    entry(2, float_texture(false)),
                ],
            });
            let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer terrain material"),
                entries: &[
                    entry(0, float_texture(true)),
                    entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                ],
            });
            let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("renderer terrain"),
                bind_group_layouts: &[&frame, &material],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("renderer terrain"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            (frame, material, pipeline, module)
        })
    }

    fn pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, kind: Kind) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&(format, kind)) {
            return p.clone();
        }
        let (_, _, layout, module) = self.layout(device);
        // Direct3D 7 blends alpha with the colour's factors
        let blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("renderer terrain"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 40,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Uint32, 2 => Uint32x2, 3 => Float32, 4 => Float32x2, 5 => Uint32
                    ],
                }],
            },
            primitive: wgpu::PrimitiveState { topology: kind.topology(), cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: kind.depth().0,
                depth_compare: kind.depth().1,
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
                    blend: if kind == Kind::Grid {
                        None
                    } else {
                        Some(wgpu::BlendState { color: blend, alpha: blend })
                    },
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert((format, kind), pipeline.clone());
        pipeline
    }

    fn sampler(&mut self, device: &wgpu::Device, s: TerrainSampler) -> wgpu::Sampler {
        self.samplers
            .entry((s.mip_linear, s.anisotropy))
            .or_insert_with(|| {
                let linear = s.mip_linear || s.anisotropy > 1;
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("renderer terrain"),
                    address_mode_u: wgpu::AddressMode::ClampToEdge,
                    address_mode_v: wgpu::AddressMode::ClampToEdge,
                    address_mode_w: wgpu::AddressMode::ClampToEdge,
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: if linear { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest },
                    lod_min_clamp: 0.0,
                    lod_max_clamp: 32.0,
                    anisotropy_clamp: s.anisotropy.max(1),
                    ..Default::default()
                })
            })
            .clone()
    }

    /// The grid's textures for `size`, made again (empty) when the size changed.
    fn grid(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &Grid {
        if !self.holds(size) {
            self.grid = Some(Grid {
                size,
                points: float_texture(device, "renderer terrain points", size),
                window: float_texture(device, "renderer terrain window", size),
            });
        }
        self.grid.as_ref().expect("the grid")
    }

    /// Uploads the frame's chunks and window, then draws the terrain into the targets; the number of draw calls.
    pub fn draw(&mut self, t: &TerrainDraw, textures: &mut Textures, targets: &FrameTargets<'_>) -> u64 {
        let (device, queue) = (targets.device, targets.queue);
        if t.points.0 == 0 || t.points.1 == 0 {
            return 0;
        }
        {
            let grid = self.grid(device, t.points);
            for chunk in &t.chunks {
                write_rect(queue, &grid.points, chunk.rect, &chunk.texels);
            }
            write_rect(queue, &grid.window, t.window.rect, &t.window.texels);
        }
        if t.draws.is_empty() && t.highlights.is_empty() && t.grid_draws.is_empty() {
            return 0;
        }
        let Some(frame) = self.frame_group(targets, t) else { return 0 };
        let pipeline = self.pipeline(device, targets.color_format, Kind::Terrain);
        let highlight_pipeline = self.pipeline(device, targets.color_format, Kind::Highlight);
        let grid_pipeline = (!t.grid_draws.is_empty()).then(|| self.pipeline(device, targets.color_format, Kind::Grid));
        let groups =
            self.material_groups(targets, textures, t.sampler, t.draws.iter().map(|d| (d.texture, d.point_sample)));
        let white = self.material_groups(targets, textures, t.sampler, [(None, false)]).remove(0);
        let grid_groups = if t.grid_draws.is_empty() {
            Vec::new()
        } else {
            self.line_material_groups(targets, textures, t.grid_draws.iter().map(|d| d.texture))
        };
        let highlights_from = t.corners.len() as u32;
        let grid_from = highlights_from + t.highlights.len() as u32;
        let vertex_buffer =
            terrain_corner_buffer(device, &t.corners, &t.draws, t.highlights.iter().chain(&t.grid_corners));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = begin(&mut encoder, targets, &frame);
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &frame.group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            for (d, group) in t.draws.iter().zip(&groups) {
                pass.set_bind_group(1, group, &[]);
                pass.draw(d.corners.clone(), 0..1);
            }
            if !t.highlights.is_empty() {
                pass.set_pipeline(&highlight_pipeline);
                pass.set_bind_group(1, &white, &[]);
                pass.draw(highlights_from..highlights_from + t.highlights.len() as u32, 0..1);
            }
            if let Some(grid_pipeline) = &grid_pipeline {
                let [x, y, w, h] = frame.viewport;
                pass.set_viewport(x, y, w, h, 0.0, 0.0);
                pass.set_pipeline(grid_pipeline);
                for (d, group) in t.grid_draws.iter().zip(&grid_groups) {
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(grid_from + d.corners.start..grid_from + d.corners.end, 0..1);
                }
            }
        }
        queue.submit(Some(encoder.finish()));
        t.draws.len() as u64 + u64::from(!t.highlights.is_empty()) + t.grid_draws.len() as u64
    }

    /// Draws the frame's water (`t.water`) into the targets over the textures the terrain's draw uploaded this frame;
    /// the number of draw calls.
    pub fn draw_water(&mut self, t: &TerrainDraw, textures: &mut Textures, targets: &FrameTargets<'_>) -> u64 {
        let Some(water) = t.water.as_ref() else { return 0 };
        if water.draws.is_empty() || !self.holds(t.points) {
            return 0;
        }
        let Some(frame) = self.frame_group(targets, t) else { return 0 };
        let device = targets.device;
        let pipeline = self.pipeline(device, targets.color_format, Kind::Water);
        let groups =
            self.material_groups(targets, textures, t.sampler, water.draws.iter().map(|d| (d.texture, d.point_sample)));
        let vertex_buffer = corner_buffer(device, water.corners.iter());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = begin(&mut encoder, targets, &frame);
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &frame.group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            for (d, group) in water.draws.iter().zip(&groups) {
                pass.set_bind_group(1, group, &[]);
                pass.draw(d.corners.clone(), 0..1);
            }
        }
        targets.queue.submit(Some(encoder.finish()));
        water.draws.len() as u64
    }

    /// The frame's bind group (the uniforms, the grid's textures) and the scaled view rectangle; None without a depth
    /// target, a grid or a view on the target.
    fn frame_group<'t>(&mut self, targets: &FrameTargets<'t>, t: &TerrainDraw) -> Option<FrameBinding<'t>> {
        let depth = targets.depth?;
        let viewport = scaled_viewport(t.viewport, targets.logical, targets.physical)?;
        let device = targets.device;
        self.layout(device);
        let grid = self.grid.as_ref()?;
        let uniform_bytes: Vec<u8> = uniforms(t).iter().flat_map(|v| v.to_le_bytes()).collect();
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("renderer terrain"),
            contents: &uniform_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let (points_view, window_view) = (
            grid.points.create_view(&wgpu::TextureViewDescriptor::default()),
            grid.window.create_view(&wgpu::TextureViewDescriptor::default()),
        );
        let (frame_layout, _, _, _) = self.layout.as_ref()?;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("renderer terrain frame"),
            layout: frame_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&points_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&window_view) },
            ],
        });
        Some(FrameBinding { group, depth, viewport })
    }

    /// A material bind group per texture (None: the white texture, untextured), sampled as `sampler` says (or with
    /// `point_sampler` when `point_sample` is true, matching `load_cliff_textures` on space maps).
    fn material_groups(
        &mut self,
        targets: &FrameTargets<'_>,
        textures: &mut Textures,
        sampler: TerrainSampler,
        materials: impl IntoIterator<Item = (Option<super::textures::TextureId>, bool)>,
    ) -> Vec<wgpu::BindGroup> {
        let (device, queue) = (targets.device, targets.queue);
        let sampler = self.sampler(device, sampler);
        let point_sampler = self
            .point_sampler
            .get_or_insert_with(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("renderer terrain point"),
                    address_mode_u: wgpu::AddressMode::ClampToEdge,
                    address_mode_v: wgpu::AddressMode::ClampToEdge,
                    address_mode_w: wgpu::AddressMode::ClampToEdge,
                    mag_filter: wgpu::FilterMode::Nearest,
                    min_filter: wgpu::FilterMode::Nearest,
                    mipmap_filter: wgpu::FilterMode::Nearest,
                    lod_min_clamp: 0.0,
                    lod_max_clamp: 32.0,
                    anisotropy_clamp: 1,
                    ..Default::default()
                })
            })
            .clone();
        let white = self.white.get_or_insert_with(|| super::textures::white(device, queue)).clone();
        let (_, material_layout, _, _) = self.layout(device);
        materials
            .into_iter()
            .map(|(texture, point_sample)| {
                let view = texture.and_then(|id| textures.view(device, queue, id).cloned()).unwrap_or(white.clone());
                let smp = if point_sample { &point_sampler } else { &sampler };
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("renderer terrain material"),
                    layout: material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(smp) },
                    ],
                })
            })
            .collect()
    }

    /// A material bind group per 3D line batch (Nearest + Repeat sampler, matching `AreaEffect` / `CircleAreaEffect`).
    fn line_material_groups(
        &mut self,
        targets: &FrameTargets<'_>,
        textures: &mut Textures,
        materials: impl IntoIterator<Item = Option<super::textures::TextureId>>,
    ) -> Vec<wgpu::BindGroup> {
        let (device, queue) = (targets.device, targets.queue);
        let sampler = self
            .line_sampler
            .get_or_insert_with(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("renderer terrain lines"),
                    address_mode_u: wgpu::AddressMode::Repeat,
                    address_mode_v: wgpu::AddressMode::Repeat,
                    address_mode_w: wgpu::AddressMode::Repeat,
                    mag_filter: wgpu::FilterMode::Nearest,
                    min_filter: wgpu::FilterMode::Nearest,
                    mipmap_filter: wgpu::FilterMode::Nearest,
                    ..Default::default()
                })
            })
            .clone();
        let white = self.white.get_or_insert_with(|| super::textures::white(device, queue)).clone();
        let (_, material_layout, _, _) = self.layout(device);
        materials
            .into_iter()
            .map(|texture| {
                let view = texture.and_then(|id| textures.view(device, queue, id).cloned()).unwrap_or(white.clone());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("renderer terrain line material"),
                    layout: material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    ],
                })
            })
            .collect()
    }
}

/// A draw's frame: its bind group, the depth target, the view rectangle in physical pixels.
struct FrameBinding<'t> {
    group: wgpu::BindGroup,
    depth: &'t wgpu::TextureView,
    viewport: [f32; 4],
}

/// The terrain corners' vertex buffer, setting `flags` bit 7 (`no_mip_bias`) on corners belonging to `point_sample`
/// draws, followed by `extra` (highlights and grid lines).
fn terrain_corner_buffer<'c>(
    device: &wgpu::Device,
    corners: &[super::terrain::TerrainCorner],
    draws: &[super::terrain::MaterialDraw],
    extra: impl Iterator<Item = &'c super::terrain::TerrainCorner>,
) -> wgpu::Buffer {
    let mut gpu_corners: Vec<[u32; 10]> = corners.iter().map(|c| c.gpu()).collect();
    for d in draws {
        if d.point_sample {
            for w in &mut gpu_corners[d.corners.start as usize..d.corners.end as usize] {
                w[3] |= 128;
            }
        }
    }
    let vertices: Vec<u8> =
        gpu_corners.into_iter().chain(extra.map(|c| c.gpu())).flatten().flat_map(|w| w.to_le_bytes()).collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("renderer terrain corners"),
        contents: &vertices,
        usage: wgpu::BufferUsages::VERTEX,
    })
}

/// The corners' vertex buffer.
fn corner_buffer<'c>(
    device: &wgpu::Device,
    corners: impl Iterator<Item = &'c super::terrain::TerrainCorner>,
) -> wgpu::Buffer {
    let vertices: Vec<u8> = corners.flat_map(|c| c.gpu()).flat_map(|w| w.to_le_bytes()).collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("renderer terrain corners"),
        contents: &vertices,
        usage: wgpu::BufferUsages::VERTEX,
    })
}

/// A render pass loading and storing the frame's colour and depth, over the view rectangle.
fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    targets: &FrameTargets<'_>,
    frame: &FrameBinding<'_>,
) -> wgpu::RenderPass<'e> {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("renderer terrain"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: targets.color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: frame.depth,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    let [x, y, w, h] = frame.viewport;
    pass.set_viewport(x, y, w, h, 0.0, 1.0);
    pass
}
