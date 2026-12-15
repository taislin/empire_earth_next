//! The models pass (R3.4) on the device: each mesh's frames and indices uploaded once ([`super::models::MeshTable`]),
//! the pieces and their states in two storage lists per flush, and one instanced draw per run of like pieces.
//!
//! The arithmetic is Direct3D 7's fixed-function lighting as the classic got it: the frame blended on the GPU (the
//! classic's `CopyAndSmooth*`: positions and normals between the two frames, colour and texture coordinate from the
//! current one), the vertex lit by the ambient times the material's ambient colour plus each directional light times
//! its diffuse colour and N.L (the material's colours, or the vertex's with GE's colour source 1), clamped; unlit, the
//! vertex colour alone; the texture modulating colour and alpha; the alpha test; the linear vertex fog over the
//! camera's depth; Direct3D 7's pixel centres. The pipeline holds the blending, the depth test and write and the
//! culling; the viewport the depth range.

use std::collections::{HashMap, HashSet};

use wgpu::util::DeviceExt;

use super::models::{
    frame_uniforms, instance_runs, piece_words, state_words, AddressMode, Blend, Compare, MeshId, MeshTable,
    ModelDraws, VERTEX_BYTES,
};
use super::sky::scaled_viewport;
use super::targets::{FrameTargets, DEPTH_FORMAT};
use super::terrain::TerrainSampler;
use super::textures::Textures;

const SHADER: &str = r#"
struct Frame { camera_inverse: mat4x4<f32>, camera_to_clip: mat4x4<f32>, pixel: vec4<f32> };
struct Piece { world: mat4x4<f32>, diffuse: vec4<f32>, ambient: vec4<f32>, specular: vec4<f32>, misc: vec4<u32> };
struct Light { diffuse: vec4<f32>, specular: vec4<f32>, to_light: vec4<f32> };
struct State {
    ambient: vec4<f32>,    // rgb, lit
    fog: vec4<f32>,        // start, end, on
    fog_color: vec4<f32>,
    modes: vec4<u32>,      // vertex colour | color_key<<1 | specular<<2, light count, alpha test code, alpha reference (bits)
    lights: array<Light, 8>,
};
@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var<storage, read> pieces: array<Piece>;
@group(0) @binding(2) var<storage, read> states: array<State>;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: u32,
    @location(3) uv: vec2<f32>,
    @location(4) next_position: vec3<f32>,
    @location(5) next_normal: vec3<f32>,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) fog: f32,
    @location(3) @interpolate(flat) state: u32,
    @location(4) @interpolate(flat) lod_bias: f32,
    @location(5) @interpolate(flat) stage_flags: u32,
    @location(6) specular: vec3<f32>,
};

@vertex
fn vs(v: In, @builtin(instance_index) instance: u32) -> Out {
    let p = pieces[instance];
    let s = states[p.misc.y];
    let fraction = bitcast<f32>(p.misc.x);
    var position = v.position;
    var normal = v.normal;
    if (fraction != 0.0) {
        let inverse = 1.0 - fraction;
        position = v.next_position * fraction + v.position * inverse;
        normal = v.normal * inverse + v.next_normal * fraction;
    }
    let world = p.world * vec4<f32>(position, 1.0);
    let camera = f.camera_inverse * world;
    var clip = f.camera_to_clip * vec4<f32>(camera.xyz, 1.0);
    clip.x = clip.x + f.pixel.x * clip.w;
    clip.y = clip.y - f.pixel.y * clip.w;
    // the ARGB dword's bytes are B, G, R, A
    let col = unpack4x8unorm(v.color).zyxw;
    var color = col;
    var spec = vec3<f32>(0.0);
    if (s.ambient.w != 0.0) {
        let n = normalize((p.world * vec4<f32>(normal, 0.0)).xyz);
        let from_vertex = (s.modes.x & 1u) != 0u;
        let spec_on = ((s.modes.x >> 2u) & 1u) != 0u;
        let n_cam = normalize((f.camera_inverse * vec4<f32>(n, 0.0)).xyz);
        let md = select(p.diffuse, col, from_vertex);
        let ma = select(p.ambient.rgb, col.rgb, from_vertex);
        var acc = ma * s.ambient.rgb;
        var sacc = vec3<f32>(0.0);
        for (var i = 0u; i < min(s.modes.y, 8u); i = i + 1u) {
            let l = s.lights[i];
            let dir = normalize(l.to_light.xyz);
            let ndl = dot(n, dir);
            acc = acc + md.rgb * l.diffuse.rgb * max(ndl, 0.0);
            if (spec_on && ndl > 0.0) {
                let dir_cam = normalize((f.camera_inverse * vec4<f32>(dir, 0.0)).xyz);
                let h = normalize(dir_cam + vec3<f32>(0.0, -1.0, 0.0));
                let ndh = max(dot(n_cam, h), 0.0);
                let shine = select(1.0, pow(ndh, p.specular.w), p.specular.w > 0.0);
                sacc = sacc + p.specular.rgb * l.specular.rgb * shine;
            }
        }
        color = vec4<f32>(clamp(acc, vec3<f32>(0.0), vec3<f32>(1.0)), md.a);
        spec = clamp(sacc, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    var out: Out;
    out.position = clip;
    out.color = color;
    out.uv = v.uv;
    out.state = p.misc.y;
    out.lod_bias = bitcast<f32>(p.misc.z);
    out.stage_flags = p.misc.w;
    out.specular = spec;
    out.fog = 1.0;
    if (s.fog.z != 0.0) {
        out.fog = clamp((s.fog.y - camera.y) / max(s.fog.y - s.fog.x, 1e-6), 0.0, 1.0);
    }
    return out;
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
    let s = states[in.state];
    let t = textureSampleBias(tex, smp, in.uv, in.lod_bias);
    let color_mode = in.stage_flags & 3u;
    let alpha_mode = (in.stage_flags >> 2u) & 3u;
    let textured = (in.stage_flags >> 4u) & 1u;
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
    let color_key = (s.modes.x >> 1u) & 1u;
    if (textured != 0u && color_key != 0u && t.a == 0.0) {
        discard;
    }
    let spec_on = ((s.modes.x >> 2u) & 1u) != 0u;
    if (spec_on) {
        rgb = min(rgb + in.specular, vec3<f32>(1.0));
    }
    if (s.modes.z != 0u && !passes(s.modes.z, round(a * 255.0), bitcast<f32>(s.modes.w))) {
        discard;
    }
    return vec4<f32>(mix(s.fog_color.rgb, rgb, in.fog), a);
}
"#;

/// A mesh on the device: every frame's vertices, every level of detail's indices.
struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    vertex_count: u32,
}

/// What a pipeline holds: the target's format, the blending, the depth test and write, the culling.
type PipelineKey = (wgpu::TextureFormat, Blend, Option<Compare>, bool, u32);

/// GE's `kBlend*` as wgpu's factor (`dx7::state::blend_value`'s order).
fn blend_factor(ge: u32) -> wgpu::BlendFactor {
    use wgpu::BlendFactor as F;
    match ge {
        0 => F::Zero,
        1 => F::One,
        2 => F::Src,
        3 => F::OneMinusSrc,
        4 => F::SrcAlpha,
        5 => F::OneMinusSrcAlpha,
        6 => F::DstAlpha,
        7 => F::OneMinusDstAlpha,
        8 => F::Dst,
        9 => F::OneMinusDst,
        10 => F::SrcAlphaSaturated,
        _ => F::One,
    }
}

/// The blending's factors (source, destination).
pub fn blend_factors(blend: Blend) -> (wgpu::BlendFactor, wgpu::BlendFactor) {
    match blend {
        Blend::Alpha => (wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::OneMinusSrcAlpha),
        Blend::Add => (wgpu::BlendFactor::One, wgpu::BlendFactor::One),
        Blend::Other(source, destination) => (blend_factor(source), blend_factor(destination)),
    }
}

/// A comparison as wgpu's.
pub fn compare_function(c: Compare) -> wgpu::CompareFunction {
    use wgpu::CompareFunction as C;
    match c {
        Compare::Never => C::Never,
        Compare::Less => C::Less,
        Compare::LessEqual => C::LessEqual,
        Compare::Equal => C::Equal,
        Compare::NotEqual => C::NotEqual,
        Compare::GreaterEqual => C::GreaterEqual,
        Compare::Greater => C::Greater,
        Compare::Always => C::Always,
    }
}

/// GE's culling as the faces wgpu culls (the classic's winding: GX's counter-clockwise front, clockwise culling
/// the back).
pub fn cull_face(culling: u32) -> Option<wgpu::Face> {
    match culling {
        1 => Some(wgpu::Face::Back),
        2 => Some(wgpu::Face::Front),
        _ => None,
    }
}

/// The models pass: its pipelines, layouts, samplers, the meshes on the device.
#[derive(Default)]
pub struct ModelPass {
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    layout: Option<(wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::PipelineLayout, wgpu::ShaderModule)>,
    samplers: HashMap<(bool, u16, AddressMode), wgpu::Sampler>,
    meshes: HashMap<MeshId, GpuMesh>,
    white: Option<wgpu::TextureView>,
}

impl ModelPass {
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
            let storage = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            };
            let frame = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer models frame"),
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                    entry(1, storage),
                    entry(2, storage),
                ],
            });
            let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("renderer models material"),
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
                label: Some("renderer models"),
                bind_group_layouts: &[&frame, &material],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("renderer models"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            (frame, material, pipeline, module)
        })
    }

    fn pipeline(&mut self, device: &wgpu::Device, key: PipelineKey) -> wgpu::RenderPipeline {
        if let Some(p) = self.pipelines.get(&key) {
            return p.clone();
        }
        let (format, blend, test, write, culling) = key;
        let (_, _, layout, module) = self.layout(device);
        let (src_factor, dst_factor) = blend_factors(blend);
        // Direct3D 7 blends alpha with the colour's factors
        let component = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
        let current = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 24, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 28, shader_location: 3 },
        ];
        let next = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 4 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 5 },
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("renderer models"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: VERTEX_BYTES,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &current,
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: VERTEX_BYTES,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &next,
                    },
                ],
            },
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull_face(culling),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: write,
                depth_compare: test.map_or(wgpu::CompareFunction::Always, compare_function),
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
                    blend: Some(wgpu::BlendState { color: component, alpha: component }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(key, pipeline.clone());
        pipeline
    }

    fn sampler(&mut self, device: &wgpu::Device, s: TerrainSampler, mode: AddressMode) -> wgpu::Sampler {
        self.samplers
            .entry((s.mip_linear, s.anisotropy, mode))
            .or_insert_with(|| {
                let linear = s.mip_linear || s.anisotropy > 1;
                let address = match mode {
                    AddressMode::Wrap => wgpu::AddressMode::Repeat,
                    AddressMode::Clamp => wgpu::AddressMode::ClampToEdge,
                    AddressMode::Mirror => wgpu::AddressMode::MirrorRepeat,
                };
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("renderer models"),
                    address_mode_u: address,
                    address_mode_v: address,
                    address_mode_w: address,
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

    /// Whether the mesh is on the device.
    pub fn holds(&self, mesh: MeshId) -> bool {
        self.meshes.contains_key(&mesh)
    }

    /// Drops every uploaded mesh from the device (called with [`MeshTable::clear`]).
    pub fn clear_meshes(&mut self) {
        self.meshes.clear();
    }

    /// Drops uploaded meshes not in `keep` (called with [`MeshTable::retain_static`] on map teardown so persistent
    /// static meshes stay uploaded across games).
    pub fn retain_meshes(&mut self, keep: &HashSet<MeshId>) {
        self.meshes.retain(|id, _| keep.contains(id));
    }

    /// Uploads the meshes of the pieces not yet on the device (their data taken from the table).
    fn upload(&mut self, device: &wgpu::Device, meshes: &mut MeshTable, draws: &ModelDraws) {
        for p in &draws.pieces {
            if self.meshes.contains_key(&p.mesh) {
                continue;
            }
            let Some(data) = meshes.take_data(p.mesh) else { continue };
            let vertices: Vec<u8> = data.vertices.iter().flat_map(|v| v.gpu()).flat_map(|w| w.to_le_bytes()).collect();
            let mut indices: Vec<u8> = data.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
            // a buffer's size is a multiple of 4
            indices.resize(indices.len().div_ceil(4) * 4, 0);
            let buffer = |label, contents: &[u8], usage| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: if contents.is_empty() { &[0; 4] } else { contents },
                    usage,
                })
            };
            let mesh = GpuMesh {
                vertices: buffer("renderer model vertices", &vertices, wgpu::BufferUsages::VERTEX),
                indices: buffer("renderer model indices", &indices, wgpu::BufferUsages::INDEX),
                vertex_count: data.vertex_count,
            };
            self.meshes.insert(p.mesh, mesh);
        }
    }

    /// Draws the pieces into the targets in their order, like ones instanced; the number of draw calls.
    pub fn draw(
        &mut self,
        draws: &ModelDraws,
        sampler: TerrainSampler,
        meshes: &mut MeshTable,
        textures: &mut Textures,
        targets: &FrameTargets<'_>,
    ) -> u64 {
        self.draw_range(draws, 0..draws.pieces.len(), sampler, meshes, textures, targets)
    }

    /// Draws `draws.pieces[piece_range]` into the targets in their order, like ones instanced; the number of draw calls.
    pub fn draw_range(
        &mut self,
        draws: &ModelDraws,
        piece_range: std::ops::Range<usize>,
        sampler: TerrainSampler,
        meshes: &mut MeshTable,
        textures: &mut Textures,
        targets: &FrameTargets<'_>,
    ) -> u64 {
        let (device, queue) = (targets.device, targets.queue);
        if piece_range.is_empty() || piece_range.end > draws.pieces.len() {
            return 0;
        }
        let slice_draws;
        let draws = if piece_range.start == 0 && piece_range.end == draws.pieces.len() {
            draws
        } else {
            slice_draws = ModelDraws {
                camera_inverse: draws.camera_inverse,
                camera_to_clip: draws.camera_to_clip,
                viewport: draws.viewport,
                pieces: draws.pieces[piece_range].to_vec(),
                states: draws.states.clone(),
            };
            &slice_draws
        };
        let Some(depth) = targets.depth else { return 0 };
        let Some([x, y, w, h]) = scaled_viewport(draws.viewport, targets.logical, targets.physical) else { return 0 };
        self.upload(device, meshes, draws);
        let white = self.white.get_or_insert_with(|| super::textures::white(device, queue)).clone();
        let words = |v: Vec<u32>| -> Vec<u8> { v.into_iter().flat_map(|w| w.to_le_bytes()).collect() };
        let frame_bytes: Vec<u8> = frame_uniforms(draws).iter().flat_map(|v| v.to_le_bytes()).collect();
        let piece_bytes = words(draws.pieces.iter().flat_map(piece_words).collect());
        let state_bytes = words(draws.states.iter().flat_map(state_words).collect());
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
        };
        let frame = buffer("renderer models frame", &frame_bytes, wgpu::BufferUsages::UNIFORM);
        let pieces = buffer("renderer models pieces", &piece_bytes, wgpu::BufferUsages::STORAGE);
        let states = buffer("renderer models states", &state_bytes, wgpu::BufferUsages::STORAGE);
        let runs = instance_runs(draws);
        let keys: Vec<PipelineKey> = runs
            .iter()
            .map(|r| {
                let s = &draws.states[draws.pieces[r.start as usize].state as usize];
                (targets.color_format, s.blend, s.depth.test, s.depth.write, s.culling)
            })
            .collect();
        let pipelines: Vec<wgpu::RenderPipeline> = keys.iter().map(|&k| self.pipeline(device, k)).collect();
        let mut samplers_by_mode: HashMap<AddressMode, wgpu::Sampler> = HashMap::new();
        for r in &runs {
            let mode = draws.pieces[r.start as usize].address_mode;
            samplers_by_mode.entry(mode).or_insert_with(|| self.sampler(device, sampler, mode));
        }
        let (frame_layout, material_layout, _, _) = self.layout.as_ref().expect("the layout");
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("renderer models frame"),
            layout: frame_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: pieces.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: states.as_entire_binding() },
            ],
        });
        let mut groups: HashMap<(Option<super::textures::TextureId>, AddressMode), wgpu::BindGroup> = HashMap::new();
        for r in &runs {
            let p = &draws.pieces[r.start as usize];
            let key = (p.texture, p.address_mode);
            groups.entry(key).or_insert_with(|| {
                let view = p.texture.and_then(|id| textures.view(device, queue, id).cloned()).unwrap_or(white.clone());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("renderer models material"),
                    layout: material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&samplers_by_mode[&p.address_mode]),
                        },
                    ],
                })
            });
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut calls = 0;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("renderer models"),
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
            pass.set_bind_group(0, &frame_group, &[]);
            for (run, pipeline) in runs.iter().zip(&pipelines) {
                let p = &draws.pieces[run.start as usize];
                let Some(mesh) = self.meshes.get(&p.mesh) else { continue };
                let (near, far) = draws.states[p.state as usize].depth.range;
                pass.set_viewport(x, y, w, h, near.clamp(0.0, 1.0), far.clamp(0.0, 1.0));
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &groups[&(p.texture, p.address_mode)], &[]);
                let frame_offset = |frame: u32| u64::from(frame) * u64::from(mesh.vertex_count) * VERTEX_BYTES;
                pass.set_vertex_buffer(0, mesh.vertices.slice(frame_offset(p.frame)..));
                pass.set_vertex_buffer(1, mesh.vertices.slice(frame_offset(p.next_frame)..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(p.indices.clone(), p.vertex_start as i32, run.clone());
                calls += 1;
            }
        }
        queue.submit(Some(encoder.finish()));
        calls
    }
}
