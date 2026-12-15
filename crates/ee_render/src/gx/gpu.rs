//! The [`Backend`] on the `wgpu` crate. Thin on purpose: every choice is made in `gx`/`keys`; this file turns them into
//! wgpu calls.

use std::collections::{HashMap, VecDeque};
use std::num::NonZeroU64;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;

use wgpu::*;

use crate::gx::abi::*;
use crate::gx::compressed::{CompressedImage, MaterialImage, RawImage};
use crate::gx::gx::{self, BlitDraw, BlitTarget, DrawCall, ReadBack, RingKind, StartConfig, StartError, SwapCaps};
use crate::gx::gx::{INDEX_RING_SIZE, UNIFORM_BINDING, UNIFORM_RING_SIZE, VERTEX_RING_SIZE};
use crate::gx::keys::{self, BlitMode, SamplerDesc};
use crate::gx::plat::gx_log;
use crate::gx::shaders;
use crate::gx::surface::SurfaceId;

/// Submissions the GPU may be behind by before `submit` waits for the oldest. Every submission keeps the objects it
/// used (bind groups and textures dropped since, the staging buffers of `write_texture`/`write_buffer`) until the GPU
/// has finished it, and nothing else bounds them: on WARP the CPU outran the GPU until DX12's shader-visible sampler
/// heap (2048 descriptors, one per live bind group) was full.
const MAX_SUBMISSIONS_IN_FLIGHT: usize = 8;
/// Texture bytes written (`write_texture`) since the last submission past which they are submitted and waited for: each
/// write keeps a staging copy until a submission has finished, and a loading screen (an epoch's textures, 4K BC7 with
/// material maps) writes for seconds with no frame submitted (private bytes up to 13 GB before this).
const STAGED_FLUSH_BYTES: u64 = 256 << 20;
/// Presented frames the GPU may be behind by before a present waits for the oldest one's work (DXGI's frame latency).
const MAX_FRAMES_IN_FLIGHT: usize = 2;
/// How long a wait for the GPU polls before it gives up (and says so).
const GPU_WAIT_MS: u64 = 10_000;

/// Polls the device until `done` (no blocking wait: a blocking device poll never returned in an x64 session, wgpu-native
/// v29 on DX12/WARP); false after `timeout_ms` of real time. Real time, not the game's clock: the harness's time
/// factor (`EE_TEST_TIME_FACTOR`, PlatSim) speeds the game's clock up, not the GPU, and at 32 x the 10 s were 0.3 s,
/// shorter than WARP's first frames (the null 3D device's read-backs timed out in every run on wgpu 27, now and
/// then on wgpu 24).
fn poll_until(core: &Core, done: impl Fn() -> bool, timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    let timeout = std::time::Duration::from_millis(timeout_ms);
    let mut spin = 0u64;
    loop {
        if done() {
            return true;
        }
        let _ = core.device.poll(PollType::Poll);
        core.instance.poll_all(false);
        if done() {
            return true;
        }
        if start.elapsed() > timeout {
            return false;
        }
        if spin > 1000 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        } else if spin > 64 {
            std::thread::yield_now();
        }
        spin += 1;
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// wgpu-native's `get_base_device_limits_from_adapter_limits`: the default limits at the adapter's texture sizes, falling
/// back to the downlevel sets.
fn base_limits(adapter: &Limits) -> Limits {
    let default = Limits::default();
    let dim_1d = adapter.max_texture_dimension_1d.min(default.max_texture_dimension_1d);
    let dim_2d = adapter.max_texture_dimension_2d.min(default.max_texture_dimension_2d);
    let dim_3d = adapter.max_texture_dimension_3d.min(default.max_texture_dimension_3d);
    let with = |base: Limits| Limits {
        max_texture_dimension_1d: dim_1d,
        max_texture_dimension_2d: dim_2d,
        max_texture_dimension_3d: dim_3d,
        ..base
    };
    let candidate = with(Limits::default());
    if candidate.check_limits(adapter) {
        return candidate;
    }
    let candidate = with(Limits::downlevel_defaults());
    if candidate.check_limits(adapter) {
        return candidate;
    }
    with(Limits::downlevel_webgl2_defaults())
}

fn backend_number(backend: Backend) -> u32 {
    match backend {
        Backend::Noop => 1,
        Backend::BrowserWebGpu => 2,
        Backend::Dx12 => 4,
        Backend::Metal => 5,
        Backend::Vulkan => 6,
        Backend::Gl => 7,
    }
}

fn device_type_number(device_type: DeviceType) -> u32 {
    match device_type {
        DeviceType::DiscreteGpu => 1,
        DeviceType::IntegratedGpu => 2,
        DeviceType::Cpu => 3,
        DeviceType::VirtualGpu | DeviceType::Other => 4,
    }
}

const WHITE: [u8; 4] = [255, 255, 255, 255];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PipelineId {
    Fixed(u32),
    Blit(BlitMode, TextureFormat, bool),
}

#[derive(Default)]
struct GpuSurface {
    texture: Option<Texture>,
    view: Option<TextureView>,
    target_view: Option<TextureView>,
    /// the material map (binding 3), when the texture has one
    material: Option<(Texture, TextureView)>,
    groups: HashMap<u32, BindGroup>,
    swap: Option<wgpu::Surface<'static>>,
    frame: Option<SurfaceTexture>,
    frame_view: Option<TextureView>,
}

struct Core {
    instance: Instance,
    adapter: Adapter,
    device: Device,
    queue: Queue,
    vertex_ring: Buffer,
    index_ring: Buffer,
    uniform_ring: Buffer,
    layout: BindGroupLayout,
    pipeline_layout: PipelineLayout,
    shaders: [ShaderModule; 2],
    blit_shader: ShaderModule,
    pipelines: HashMap<PipelineId, RenderPipeline>,
    samplers: HashMap<u32, Sampler>,
    white_view: TextureView,
    white_groups: HashMap<u32, BindGroup>,
    /// no material map: alpha 0, the shader's "none"
    no_material_view: TextureView,
}

#[derive(Default)]
pub struct WgpuBackend {
    core: Option<Core>,
    surfaces: Vec<GpuSurface>,
    encoder: Option<CommandEncoder>,
    pass: Option<RenderPass<'static>>,
    pass_pipeline: Option<PipelineId>,
    /// one flag per submission the GPU has not been seen to finish, oldest first
    in_flight: VecDeque<Arc<AtomicBool>>,
    /// the flags of the presented frames' last submissions, oldest first
    frames: VecDeque<Arc<AtomicBool>>,
    /// a wait for the GPU timed out (logged once)
    wait_timed_out: bool,
    /// `get_current_texture` errors logged (the first 8)
    acquire_errors_logged: u32,
    /// texture bytes written since the last submission ([`STAGED_FLUSH_BYTES`])
    staged_bytes: u64,
}

impl WgpuBackend {
    fn core(&self) -> &Core {
        self.core.as_ref().expect("wgpu started")
    }

    fn slot(&mut self, id: SurfaceId) -> &mut GpuSurface {
        if self.surfaces.len() <= id {
            self.surfaces.resize_with(id + 1, GpuSurface::default);
        }
        &mut self.surfaces[id]
    }

    fn encoder(&mut self) -> &mut CommandEncoder {
        if self.encoder.is_none() {
            let encoder = self.core().device.create_command_encoder(&CommandEncoderDescriptor::default());
            self.encoder = Some(encoder);
        }
        self.encoder.as_mut().unwrap()
    }

    fn group(&mut self, texture: Option<SurfaceId>, sampler_key: u32) -> BindGroup {
        let mut view = None;
        let mut material = None;
        if let Some(id) = texture {
            if let Some(found) = self.slot(id).groups.get(&sampler_key) {
                return found.clone();
            }
            view = self.slot(id).view.clone();
            material = self.slot(id).material.as_ref().map(|(_, v)| v.clone());
        } else if let Some(found) = self.core().white_groups.get(&sampler_key) {
            return found.clone();
        }
        let sampler = self.sampler(sampler_key);
        let core = self.core();
        let view = view.unwrap_or_else(|| core.white_view.clone());
        let material = material.unwrap_or_else(|| core.no_material_view.clone());
        let group = core.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &core.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer(BufferBinding {
                        buffer: &core.uniform_ring,
                        offset: 0,
                        size: NonZeroU64::new(UNIFORM_BINDING),
                    }),
                },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&material) },
            ],
        });
        match texture {
            Some(id) => {
                self.slot(id).groups.insert(sampler_key, group.clone());
            }
            None => {
                self.core.as_mut().unwrap().white_groups.insert(sampler_key, group.clone());
            }
        }
        group
    }

    /// Drops the finished submissions from the front of `in_flight`.
    fn retire(&mut self) {
        while self.in_flight.front().is_some_and(|done| done.load(Ordering::SeqCst)) {
            self.in_flight.pop_front();
        }
    }

    /// Waits until the GPU has finished the submission `done` stands for (and every earlier one).
    fn wait_for(&mut self, done: &AtomicBool) {
        if !poll_until(self.core(), || done.load(Ordering::SeqCst), GPU_WAIT_MS) && !self.wait_timed_out {
            self.wait_timed_out = true;
            gx_log(&format!(
                "GX: the GPU is {} submissions behind after {} ms; not waiting for it",
                self.in_flight.len(),
                GPU_WAIT_MS
            ));
        }
        self.retire();
    }

    /// After a present: at most `MAX_FRAMES_IN_FLIGHT` frames' work unfinished.
    fn frame_presented(&mut self) {
        // the frame's blit was the last submission (gone from `in_flight` when finished, with every earlier one)
        if let Some(last) = self.in_flight.back() {
            self.frames.push_back(last.clone());
        }
        while self.frames.len() > MAX_FRAMES_IN_FLIGHT {
            let oldest = self.frames.pop_front().unwrap();
            self.wait_for(&oldest);
        }
    }

    fn sampler(&mut self, key: u32) -> Sampler {
        if let Some(found) = self.core().samplers.get(&key) {
            return found.clone();
        }
        let SamplerDesc { address, min_filter, mag_filter, mip_filter, lod_min, lod_max, anisotropy } =
            keys::sampler_desc(key);
        let sampler = self.core().device.create_sampler(&SamplerDescriptor {
            label: None,
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter,
            min_filter,
            mipmap_filter: mip_filter,
            lod_min_clamp: lod_min,
            lod_max_clamp: lod_max,
            compare: None,
            anisotropy_clamp: anisotropy,
            border_color: None,
        });
        self.core.as_mut().unwrap().samplers.insert(key, sampler.clone());
        sampler
    }

    fn pipeline(&mut self, id: PipelineId) -> RenderPipeline {
        if let Some(found) = self.core().pipelines.get(&id) {
            return found.clone();
        }
        let pipeline = match id {
            PipelineId::Fixed(key) => self.create_fixed_pipeline(key),
            PipelineId::Blit(mode, format, depth) => self.create_blit_pipeline(mode, format, depth),
        };
        self.core.as_mut().unwrap().pipelines.insert(id, pipeline.clone());
        pipeline
    }

    fn create_fixed_pipeline(&self, key: u32) -> RenderPipeline {
        let core = self.core();
        let desc = keys::pipeline_desc(key);
        let attributes = [
            VertexAttribute { format: VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            VertexAttribute { format: VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            VertexAttribute { format: VertexFormat::Unorm8x4, offset: 24, shader_location: 2 }, // the ARGB dword (swizzled)
            VertexAttribute { format: VertexFormat::Float32x2, offset: 28, shader_location: 3 },
        ];
        let buffers =
            [VertexBufferLayout { array_stride: 36, step_mode: VertexStepMode::Vertex, attributes: &attributes }];
        let module = &core.shaders[usize::from(desc.flat)];
        let targets = [Some(ColorTargetState {
            format: TextureFormat::Bgra8Unorm,
            blend: desc.blend,
            write_mask: ColorWrites::ALL,
        })];
        core.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&core.pipeline_layout),
            vertex: VertexState {
                module,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            // Direct3D culls by screen winding: CCW culls counter-clockwise triangles, CW clockwise ones
            primitive: PrimitiveState {
                topology: desc.topology,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: desc.cull,
                unclipped_depth: false,
                polygon_mode: PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: desc.depth.then_some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: desc.z_write,
                depth_compare: desc.z_compare,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview: None,
            cache: None,
        })
    }

    fn create_blit_pipeline(&self, mode: BlitMode, format: TextureFormat, depth: bool) -> RenderPipeline {
        let core = self.core();
        let write_mask = if mode == BlitMode::Depth { ColorWrites::empty() } else { ColorWrites::ALL };
        let targets = [Some(ColorTargetState { format, blend: keys::blit_blend(mode), write_mask })];
        core.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&core.pipeline_layout),
            vertex: VertexState {
                module: &core.blit_shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: depth.then_some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: mode == BlitMode::Depth,
                depth_compare: CompareFunction::Always,
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &core.blit_shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview: None,
            cache: None,
        })
    }

    fn set_pipeline(&mut self, id: PipelineId) {
        if self.pass_pipeline == Some(id) {
            return;
        }
        let pipeline = self.pipeline(id);
        self.pass.as_mut().expect("an open pass").set_pipeline(&pipeline);
        self.pass_pipeline = Some(id);
    }
}

fn create_shader(device: &Device, source: &str) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) })
}

fn create_ring(device: &Device, size: u64, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: None,
        size,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl WgpuBackend {
    /// A texture of `image`'s format and levels, every level written (the blocks of the physical, 4-aligned size).
    fn upload_compressed(&mut self, image: &CompressedImage) -> Texture {
        let core = self.core();
        // the GPU wants the largest level a multiple of the block: a file's odd size keeps its levels to that
        let (width, height) = (image.width & !3, image.height & !3);
        let (width, height) = (width.max(4), height.max(4));
        let texture = core.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: image.levels.len() as u32,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: image.format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let block = image.block_bytes();
        let mut written = 0u64;
        for (i, level) in image.levels.iter().enumerate() {
            let (w, h) = ((width >> i).max(1), (height >> i).max(1));
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            let needed = (bw * bh * block) as usize;
            let file_bw = (image.width >> i).max(1).div_ceil(4);
            if level.len() < needed || file_bw < bw {
                break;
            }
            // the file's rows may be wider than the GPU's (an odd size cut down): copy row by row of blocks
            let rows: Vec<u8>;
            let data = if file_bw == bw {
                &level[..needed]
            } else {
                rows = (0..bh as usize)
                    .flat_map(|r| {
                        let start = r * (file_bw * block) as usize;
                        level[start..start + (bw * block) as usize].iter().copied()
                    })
                    .collect();
                &rows[..]
            };
            core.queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: i as u32,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                data,
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bw * block), rows_per_image: Some(bh) },
                Extent3d { width: bw * 4, height: bh * 4, depth_or_array_layers: 1 },
            );
            written += data.len() as u64;
        }
        self.staged(written);
        texture
    }

    /// A texture of an uncompressed RGBA8 material map (`<name>_m.png`), one level.
    fn upload_rgba(&mut self, image: &RawImage) -> Texture {
        let core = self.core();
        let texture = core.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        core.queue.write_texture(
            TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &image.pixels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
        );
        self.staged(image.pixels.len() as u64);
        texture
    }

    /// `bytes` more written to textures: past [`STAGED_FLUSH_BYTES`] the writes are submitted and waited for, which
    /// frees their staging copies.
    fn staged(&mut self, bytes: u64) {
        self.staged_bytes += bytes;
        if self.staged_bytes < STAGED_FLUSH_BYTES {
            return;
        }
        self.staged_bytes = 0;
        let queue = &self.core().queue;
        queue.submit(std::iter::empty());
        let done = Arc::new(AtomicBool::new(false));
        let signal = done.clone();
        queue.on_submitted_work_done(move || signal.store(true, Ordering::SeqCst));
        self.in_flight.push_back(done.clone());
        self.wait_for(&done);
    }
}

impl crate::gx::gx::Backend for WgpuBackend {
    fn start(&mut self, config: &StartConfig) -> Result<gx::AdapterInfo, StartError> {
        let instance = Instance::new(&InstanceDescriptor {
            backends: config.backends,
            flags: config.flags,
            backend_options: BackendOptions {
                gl: GlBackendOptions::default(),
                dx12: Dx12BackendOptions {
                    shader_compiler: if config.dxc { Dx12Compiler::StaticDxc } else { Dx12Compiler::Fxc },
                    ..Dx12BackendOptions::default()
                },
                ..BackendOptions::default()
            },
            ..InstanceDescriptor::default()
        });
        let mut adapter = None;
        for fallback in 0..2 {
            // Windows: DX12 (WARP without a GPU), else Vulkan; Linux: Vulkan; macOS: Metal
            adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                force_fallback_adapter: fallback != 0 || config.force_fallback,
                compatible_surface: None,
            }))
            .ok();
            if adapter.is_some() {
                break;
            }
        }
        let adapter = adapter.ok_or(StartError::NoAdapter)?;
        let limits = base_limits(&adapter.limits());
        // block-compressed textures (.dds, crate::gx::compressed) where the GPU samples them
        let bc = adapter.features().contains(Features::TEXTURE_COMPRESSION_BC);
        crate::gx::compressed::set_bc_supported(bc);
        let (device, queue) = block_on(adapter.request_device(&DeviceDescriptor {
            label: None,
            required_features: if bc { Features::TEXTURE_COMPRESSION_BC } else { Features::empty() },
            required_limits: limits,
            memory_hints: MemoryHints::default(),
            ..DeviceDescriptor::default()
        }))
        .map_err(|_| StartError::NoDevice)?;
        device.on_uncaptured_error(std::sync::Arc::new(|error| {
            // WGPUErrorType's numbering; the default handler panics, the C++ logged
            let kind = match &error {
                wgpu::Error::OutOfMemory { .. } => 3,
                wgpu::Error::Validation { .. } => 2,
                wgpu::Error::Internal { .. } => 4,
            };
            gx_log(&format!("GX: wgpu error {kind}: {error}"));
        }));
        let info = adapter.get_info();

        let vertex_ring = create_ring(&device, VERTEX_RING_SIZE, BufferUsages::VERTEX);
        let index_ring = create_ring(&device, INDEX_RING_SIZE, BufferUsages::INDEX);
        let uniform_ring = create_ring(&device, UNIFORM_RING_SIZE, BufferUsages::UNIFORM);
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shaders = [
            create_shader(&device, &shaders::fixed_function_shader(false)),
            create_shader(&device, &shaders::fixed_function_shader(true)),
        ];
        let blit_shader = create_shader(&device, shaders::BLIT_SHADER);
        let white = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Bgra8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let white_view = white.create_view(&TextureViewDescriptor::default());
        let no_material = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let no_material_view = no_material.create_view(&TextureViewDescriptor::default());
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &no_material,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &[128, 128, 0, 0],
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        queue.write_texture(
            TexelCopyTextureInfo { texture: &white, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            &WHITE,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        self.core = Some(Core {
            instance,
            adapter,
            device,
            queue,
            vertex_ring,
            index_ring,
            uniform_ring,
            layout,
            pipeline_layout,
            shaders,
            blit_shader,
            pipelines: HashMap::new(),
            samplers: HashMap::new(),
            white_view,
            white_groups: HashMap::new(),
            no_material_view,
        });
        Ok(gx::AdapterInfo {
            name: info.name.clone(),
            vendor_id: info.vendor,
            device_id: info.device,
            backend: backend_number(info.backend),
            device_type: device_type_number(info.device_type),
        })
    }

    fn create_texture(&mut self, id: SurfaceId, width: u32, height: u32, mip_levels: u32, is_z: bool) -> bool {
        let (format, usage) = if is_z {
            (TextureFormat::Depth32Float, TextureUsages::RENDER_ATTACHMENT)
        } else {
            (
                TextureFormat::Bgra8Unorm,
                TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_DST
                    | TextureUsages::COPY_SRC
                    | TextureUsages::RENDER_ATTACHMENT,
            )
        };
        let texture = self.core().device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: mip_levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let target_view = texture.create_view(&TextureViewDescriptor {
            label: None,
            format: Some(format),
            dimension: Some(TextureViewDimension::D2),
            usage: None,
            aspect: TextureAspect::All,
            base_mip_level: 0,
            mip_level_count: Some(1),
            base_array_layer: 0,
            array_layer_count: Some(1),
        });
        let slot = self.slot(id);
        slot.texture = Some(texture);
        slot.view = Some(view);
        slot.target_view = Some(target_view);
        true
    }

    fn create_compressed(&mut self, id: SurfaceId, image: &CompressedImage) -> bool {
        if !crate::gx::compressed::bc_supported() || image.levels.is_empty() {
            return false;
        }
        let texture = self.upload_compressed(image);
        let view = texture.create_view(&TextureViewDescriptor::default());
        let slot = self.slot(id);
        slot.texture = Some(texture);
        slot.view = Some(view);
        slot.target_view = None;
        slot.groups.clear();
        true
    }

    fn set_material(&mut self, id: SurfaceId, image: &MaterialImage) {
        let texture = match image {
            MaterialImage::Compressed(image) => {
                if !crate::gx::compressed::bc_supported() || image.levels.is_empty() {
                    return;
                }
                self.upload_compressed(image)
            }
            MaterialImage::Rgba(image) => self.upload_rgba(image),
        };
        let view = texture.create_view(&TextureViewDescriptor::default());
        let slot = self.slot(id);
        slot.material = Some((texture, view));
        slot.groups.clear();
    }

    fn release_surface(&mut self, id: SurfaceId) {
        if let Some(slot) = self.surfaces.get_mut(id) {
            *slot = GpuSurface::default();
        }
    }

    fn write_ring(&mut self, ring: RingKind, offset: u64, data: &[u8]) {
        let core = self.core();
        let buffer = match ring {
            RingKind::Vertex => &core.vertex_ring,
            RingKind::Index => &core.index_ring,
            RingKind::Uniform => &core.uniform_ring,
        };
        core.queue.write_buffer(buffer, offset, data);
    }

    fn upload_level(&mut self, top: SurfaceId, mip: u32, width: u32, height: u32, bgra: &[u8]) {
        let Some(texture) = self.slot(top).texture.clone() else { return };
        self.core().queue.write_texture(
            TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            bgra,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.staged(bgra.len() as u64);
    }

    fn read_texture(&mut self, id: SurfaceId, width: u32, height: u32) -> ReadBack {
        let Some(texture) = self.slot(id).texture.clone() else { return ReadBack::Failed };
        let core = self.core();
        let row = (width * 4 + 255) & !255;
        let size = u64::from(row) * u64::from(height);
        let buffer = core.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = core.device.create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
            },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        core.queue.submit(Some(encoder.finish()));
        let done = Arc::new(AtomicI32::new(0));
        let signal = done.clone();
        buffer.slice(..).map_async(MapMode::Read, move |result| {
            signal.store(if result.is_ok() { 1 } else { -1 }, Ordering::SeqCst);
        });
        // give the copy up to 10 s
        if !poll_until(core, || done.load(Ordering::SeqCst) != 0, GPU_WAIT_MS) {
            return ReadBack::TimedOut;
        }
        // the copy came after every earlier submission
        for earlier in self.in_flight.drain(..) {
            earlier.store(true, Ordering::SeqCst);
        }
        if done.load(Ordering::SeqCst) < 0 {
            return ReadBack::Failed;
        }
        let mut rows = vec![0u8; width as usize * height as usize * 4];
        {
            let mapped = buffer.slice(..).get_mapped_range();
            for y in 0..height as usize {
                rows[y * width as usize * 4..][..width as usize * 4]
                    .copy_from_slice(&mapped[y * row as usize..][..width as usize * 4]);
            }
        }
        buffer.unmap();
        ReadBack::Pixels(rows)
    }

    fn begin_pass(&mut self, target: SurfaceId, depth: Option<SurfaceId>) {
        let target_view = self.slot(target).target_view.clone().expect("the target has a texture");
        let depth_view = depth.and_then(|d| self.slot(d).target_view.clone());
        let encoder = self.encoder();
        let pass = encoder
            .begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
                })],
                depth_stencil_attachment: depth_view.as_ref().map(|view| RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(Operations { load: LoadOp::Load, store: StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            })
            .forget_lifetime();
        self.pass = Some(pass);
        self.pass_pipeline = None;
    }

    fn end_pass(&mut self) {
        self.pass = None;
        self.pass_pipeline = None;
    }

    fn submit(&mut self) {
        self.pass = None;
        self.pass_pipeline = None;
        if let Some(encoder) = self.encoder.take() {
            self.staged_bytes = 0;
            let queue = &self.core().queue;
            queue.submit(Some(encoder.finish()));
            let done = Arc::new(AtomicBool::new(false));
            let signal = done.clone();
            queue.on_submitted_work_done(move || signal.store(true, Ordering::SeqCst));
            self.in_flight.push_back(done);
            self.retire();
            while self.in_flight.len() > MAX_SUBMISSIONS_IN_FLIGHT {
                let oldest = self.in_flight[0].clone();
                self.wait_for(&oldest);
            }
        }
    }

    fn draw_blit(&mut self, draw: &BlitDraw) {
        let format = match draw.format {
            BlitTarget::Surface => TextureFormat::Bgra8Unorm,
            BlitTarget::Swap(format) => format,
        };
        let group = self.group(draw.source, draw.sampler_key);
        self.set_pipeline(PipelineId::Blit(draw.mode, format, draw.depth));
        let pass = self.pass.as_mut().expect("an open pass");
        pass.set_viewport(0.0, 0.0, draw.width as f32, draw.height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, draw.width, draw.height);
        pass.set_bind_group(0, &group, &[draw.uniform_offset]);
        pass.draw(0..6, 0..1);
    }

    fn draw(&mut self, draw: &DrawCall) {
        let group = self.group(draw.texture, draw.sampler_key);
        self.set_pipeline(PipelineId::Fixed(draw.pipeline_key));
        let core = self.core.as_ref().expect("wgpu started");
        let pass = self.pass.as_mut().expect("an open pass");
        let [x, y, w, h, min_z, max_z] = draw.viewport;
        pass.set_viewport(x, y, w, h, min_z, max_z);
        pass.set_scissor_rect(0, 0, draw.scissor.0, draw.scissor.1);
        pass.set_bind_group(0, &group, &[draw.uniform_offset]);
        pass.set_vertex_buffer(0, core.vertex_ring.slice(draw.vertex_offset..draw.vertex_offset + draw.vertex_bytes));
        if let Some((offset, bytes, count)) = draw.index {
            pass.set_index_buffer(core.index_ring.slice(offset..offset + bytes), IndexFormat::Uint16);
            pass.draw_indexed(0..count, 0, 0..1);
        } else {
            pass.draw(0..draw.vertex_count, 0..1);
        }
    }

    fn swap_create(&mut self, primary: SurfaceId, native: &NativeWindow) -> bool {
        let instance = &self.core().instance;
        let surface = if native.kind == PLAT_NATIVE_APPKIT {
            // wgpu attaches a CAMetalLayer to the NSView. AppKit requires that work on
            // the main thread even when the first present comes from the graphics thread.
            // The synchronous call completes before the window can be released.
            let instance = instance.clone();
            let view = native.window.expose_provenance();
            ee_base::plat_winit::dispatch_main(move || {
                let native = NativeWindow {
                    kind: PLAT_NATIVE_APPKIT,
                    window: std::ptr::with_exposed_provenance_mut(view),
                    ..Default::default()
                };
                create_swap_surface(&instance, &native)
            })
            .flatten()
        } else {
            create_swap_surface(instance, native)
        };
        let Some(surface) = surface else { return false };
        self.slot(primary).swap = Some(surface);
        true
    }

    fn swap_caps(&mut self, primary: SurfaceId) -> SwapCaps {
        let adapter = self.core().adapter.clone();
        let surface = self.slot(primary).swap.as_ref().expect("a swap chain");
        let caps = surface.get_capabilities(&adapter);
        SwapCaps { formats: caps.formats, present_modes: caps.present_modes }
    }

    fn swap_configure(
        &mut self,
        primary: SurfaceId,
        format: TextureFormat,
        width: u32,
        height: u32,
        mode: PresentMode,
    ) {
        let device = self.core().device.clone();
        let surface = self.slot(primary).swap.as_ref().expect("a swap chain");
        surface.configure(
            &device,
            &SurfaceConfiguration {
                usage: TextureUsages::RENDER_ATTACHMENT,
                format,
                width,
                height,
                present_mode: mode,
                desired_maximum_frame_latency: 2,
                alpha_mode: CompositeAlphaMode::Auto,
                view_formats: Vec::new(),
            },
        );
    }

    fn swap_acquire(&mut self, primary: SurfaceId) -> bool {
        let slot = self.slot(primary);
        let surface = slot.swap.as_ref().expect("a swap chain");
        match surface.get_current_texture() {
            Ok(frame) => {
                slot.frame_view = Some(frame.texture.create_view(&TextureViewDescriptor::default()));
                slot.frame = Some(frame);
                true
            }
            Err(error) => {
                if self.acquire_errors_logged < 8 {
                    self.acquire_errors_logged += 1;
                    gx_log(&format!("GX: no swap chain image: {error}"));
                }
                false
            }
        }
    }

    fn swap_begin_pass(&mut self, primary: SurfaceId) {
        let view = self.slot(primary).frame_view.clone().expect("an acquired frame");
        let encoder = self.encoder();
        let pass = encoder
            .begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            })
            .forget_lifetime();
        self.pass = Some(pass);
        self.pass_pipeline = None;
    }

    fn swap_present(&mut self, primary: SurfaceId) {
        let slot = self.slot(primary);
        slot.frame_view = None;
        if let Some(frame) = slot.frame.take() {
            frame.present();
        }
        self.frame_presented();
    }

    fn overlay(&mut self, target: SurfaceId, logical: (u32, u32), draw: &mut dyn FnMut(&gx::OverlayTarget<'_>)) {
        let Some(core) = self.core.as_ref() else { return };
        let Some(slot) = self.surfaces.get(target) else { return };
        let (Some(texture), Some(view)) = (slot.texture.as_ref(), slot.target_view.as_ref()) else { return };
        draw(&gx::OverlayTarget {
            adapter: &core.adapter,
            device: &core.device,
            queue: &core.queue,
            view,
            format: texture.format(),
            physical: (texture.width(), texture.height()),
            logical,
        });
    }

    fn frame_targets(
        &mut self,
        target: SurfaceId,
        depth: Option<SurfaceId>,
        logical: (u32, u32),
        draw: &mut dyn FnMut(&crate::renderer::FrameTargets<'_>),
    ) {
        let Some(core) = self.core.as_ref() else { return };
        let Some(slot) = self.surfaces.get(target) else { return };
        let (Some(texture), Some(view)) = (slot.texture.as_ref(), slot.target_view.as_ref()) else { return };
        let depth = depth.and_then(|d| self.surfaces.get(d)).and_then(|s| s.target_view.as_ref());
        draw(&crate::renderer::FrameTargets {
            device: &core.device,
            queue: &core.queue,
            color: view,
            color_format: texture.format(),
            depth,
            physical: (texture.width(), texture.height()),
            logical,
        });
    }

    fn live(&self) -> gx::LiveCounts {
        let Some(core) = self.core.as_ref() else { return gx::LiveCounts::default() };
        let hal = core.device.get_internal_counters().hal;
        gx::LiveCounts {
            cached_groups: self.surfaces.iter().map(|s| s.groups.len()).sum::<usize>() + core.white_groups.len(),
            bind_groups: hal.bind_groups.read(),
            textures: hal.textures.read(),
            texture_views: hal.texture_views.read(),
            samplers: hal.samplers.read(),
            buffers: hal.buffers.read(),
            in_flight: self.in_flight.iter().filter(|done| !done.load(Ordering::SeqCst)).count(),
        }
    }
}

fn create_swap_surface(instance: &Instance, native: &NativeWindow) -> Option<wgpu::Surface<'static>> {
    let target = surface_target(native)?;
    // SAFETY: The platform window owns these handles until the primary surface is dropped.
    // AppKit callers run on the main thread, where wgpu may access the view.
    unsafe { instance.create_surface_unsafe(target) }.ok()
}

/// Convert the platform window into a matching display and window pair.
fn surface_target(native: &NativeWindow) -> Option<SurfaceTargetUnsafe> {
    use raw_window_handle::*;
    let window = NonNull::new(native.window)?;
    let handles = |display: RawDisplayHandle, window: RawWindowHandle| {
        Some(SurfaceTargetUnsafe::RawHandle { raw_display_handle: display, raw_window_handle: window })
    };
    match native.kind {
        PLAT_NATIVE_WIN32 => {
            let mut window = Win32WindowHandle::new(std::num::NonZeroIsize::new(native.window as isize)?);
            window.hinstance = std::num::NonZeroIsize::new(native.display as isize);
            handles(RawDisplayHandle::Windows(WindowsDisplayHandle::new()), RawWindowHandle::Win32(window))
        }
        PLAT_NATIVE_X11 => {
            let window = XlibWindowHandle::new(window.as_ptr() as usize as std::ffi::c_ulong);
            let display = XlibDisplayHandle::new(Some(NonNull::new(native.display)?), 0);
            handles(RawDisplayHandle::Xlib(display), RawWindowHandle::Xlib(window))
        }
        PLAT_NATIVE_WAYLAND => {
            let window = WaylandWindowHandle::new(window);
            let display = WaylandDisplayHandle::new(NonNull::new(native.display)?);
            handles(RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(window))
        }
        PLAT_NATIVE_APPKIT => handles(
            RawDisplayHandle::AppKit(AppKitDisplayHandle::new()),
            RawWindowHandle::AppKit(AppKitWindowHandle::new(window)),
        ),
        _ => None,
    }
}

/// One device at a time, as in the game (one per process): WARP (d3d10warp.dll, DX12 without a GPU) faulted in
/// its own worker thread (an access violation reading freed memory) when the device tests created, used and
/// dropped devices in parallel; 3 of 45 runs of these tests under load, none of 45 one at a time. The guard is
/// declared before the Gx and kept last in TestGpu so both suites hold it through device drop.
#[cfg(test)]
pub(crate) fn device_lock() -> std::sync::MutexGuard<'static, ()> {
    static DEVICE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    DEVICE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gx::device;
    use crate::gx::directdraw::{self, DirectDraw};
    use crate::gx::fake::{FakePlatform, PlatformBase};
    use crate::gx::gx::{Backend as _, Gx};
    use crate::gx::keys::BlitMode;
    use crate::gx::modes::DisplayInfo;

    fn try_start() -> Option<Gx<WgpuBackend, PlatformBase>> {
        let mut gx = Gx::new(WgpuBackend::default(), PlatformBase::default());
        // the plain path: the first working adapter (WARP on a machine without a GPU)
        if gx.start() {
            Some(gx)
        } else {
            eprintln!("skipped: no GPU adapter reachable (no software adapter either)");
            None
        }
    }

    #[test]
    fn limits_prefer_the_defaults_and_clamp_to_the_adapter() {
        let adapter = Limits { max_texture_dimension_2d: 4096, ..Limits::default() };
        let limits = base_limits(&adapter);
        assert_eq!(limits.max_texture_dimension_2d, 4096);
        assert_eq!(limits.max_bind_groups, Limits::default().max_bind_groups);
        let adapter = Limits::downlevel_webgl2_defaults();
        let limits = base_limits(&adapter);
        assert_eq!(limits.max_storage_buffers_per_shader_stage, 0);
    }

    #[test]
    fn numberings_are_webgpu_h_values() {
        assert_eq!(backend_number(Backend::Dx12), 4);
        assert_eq!(backend_number(Backend::Vulkan), 6);
        assert_eq!(device_type_number(DeviceType::Cpu), 3);
        assert_eq!(device_type_number(DeviceType::DiscreteGpu), 1);
    }

    #[test]
    fn native_kinds_without_a_surface_are_refused() {
        assert!(surface_target(&NativeWindow::default()).is_none());
        for kind in [PLAT_NATIVE_WIN32, PLAT_NATIVE_X11, PLAT_NATIVE_WAYLAND, PLAT_NATIVE_APPKIT] {
            assert!(surface_target(&NativeWindow { kind, ..Default::default() }).is_none());
        }
        // No display for Xlib or Wayland, and the retired Metal layer tag must never be read as a view.
        for kind in [PLAT_NATIVE_X11, PLAT_NATIVE_WAYLAND, 4] {
            let n = NativeWindow { kind, window: std::ptr::dangling_mut(), ..Default::default() };
            assert!(surface_target(&n).is_none());
        }
    }

    #[test]
    fn native_handles_keep_their_platform_and_identity() {
        use raw_window_handle::{RawDisplayHandle as Display, RawWindowHandle as Window};
        let mut tokens = [0u8; 2];
        let [display, window] = tokens.each_mut().map(|v| std::ptr::from_mut(v).cast());
        let pair = |kind| {
            let native = NativeWindow { kind, display, window };
            let Some(SurfaceTargetUnsafe::RawHandle { raw_display_handle, raw_window_handle }) =
                surface_target(&native)
            else {
                panic!("missing raw handles for kind {kind}")
            };
            (raw_display_handle, raw_window_handle)
        };

        let (Display::Windows(_), Window::Win32(win)) = pair(1) else { panic!("expected Win32") };
        assert_eq!(win.hwnd.get(), window as isize);
        assert_eq!(win.hinstance.unwrap().get(), display as isize);

        let (Display::Xlib(x), Window::Xlib(win)) = pair(2) else { panic!("expected Xlib") };
        assert_eq!(x.display.unwrap().as_ptr(), display);
        assert_eq!(win.window, window as usize as std::ffi::c_ulong);

        let (Display::Wayland(wl), Window::Wayland(win)) = pair(3) else { panic!("expected Wayland") };
        assert_eq!(wl.display.as_ptr(), display);
        assert_eq!(win.surface.as_ptr(), window);

        let (Display::AppKit(_), Window::AppKit(view)) = pair(5) else { panic!("expected AppKit") };
        assert_eq!(view.ns_view.as_ptr(), window);
    }

    fn lock_read(gx: &mut Gx<WgpuBackend, PlatformBase>, id: SurfaceId) -> Vec<u32> {
        gx.for_cpu_read(id);
        let s = gx.s(id);
        let mut out = Vec::new();
        for y in 0..s.height {
            for x in 0..s.width {
                out.push(s.read_pixel(x, y));
            }
        }
        out
    }

    fn target(gx: &mut Gx<WgpuBackend, PlatformBase>, dd: &DirectDraw, w: u32, h: u32) -> SurfaceId {
        let desc = GxSurfaceDesc {
            dwFlags: (GXSD_WIDTH | GXSD_HEIGHT) as _,
            dwWidth: w as _,
            dwHeight: h as _,
            ddsCaps: GxSCaps { dwCaps: GXSCAPS_3DDEVICE as _, dwCaps2: 0 },
            ..Default::default()
        };
        directdraw::create_surface(gx, dd, &desc).unwrap()
    }

    /// A fill through the GPU and a read-back: real device, real shader, real map.
    #[test]
    fn device_gpu_fill_reads_back_exact() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let id = target(&mut gx, &dd, 8, 8);
        let (color, rect) = (Some([1.0f32, 0.0, 0.0, 1.0]), Rect::new(0, 0, 8, 8));
        gx.blit(id, &rect, None, None, BlitMode::Fill, color, 0.0, false);
        gx.submit();
        let pixels = lock_read(&mut gx, id);
        assert_eq!(pixels[0] & 0x00ff_ffff, 0x00ff_0000);
        assert!(pixels.iter().all(|p| *p == pixels[0]));
    }

    /// The fixed-function pipeline on the device: an unlit triangle covering the target, fill colour from the vertices.
    #[test]
    fn device_draw_runs_the_fixed_function_shader() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let id = target(&mut gx, &dd, 16, 16);
        let mut dev = directdraw::create_device(&mut gx, id);
        dev.set_render_state(GXRS_LIGHTING as u32, 0);
        dev.set_render_state(GXRS_CULLMODE as u32, 1);
        dev.set_stage_state(0, GXTSS_COLOROP as u32, u64::from(GXTOP_DISABLE));
        let mut vb = device::VertexBuffer::new(GXFVF_XYZ | GXFVF_NORMAL | GXFVF_DIFFUSE | GXFVF_TEX1, 3);
        let positions = [(-1.0f32, -1.0f32), (3.0, -1.0), (-1.0, 3.0)];
        for (i, (x, y)) in positions.iter().enumerate() {
            let v = &mut vb.vertices[i * 36..][..36];
            v[0..4].copy_from_slice(&x.to_le_bytes());
            v[4..8].copy_from_slice(&y.to_le_bytes());
            v[8..12].copy_from_slice(&0.5f32.to_le_bytes());
            v[24..28].copy_from_slice(&0xff00_ff00u32.to_le_bytes());
        }
        assert_eq!(device::draw(&mut gx, &mut dev, GXPT_TRIANGLELIST, Some(&vb), 0, 3, None), GX_OK);
        gx.submit();
        let pixels = lock_read(&mut gx, id);
        assert!(pixels.iter().all(|p| *p & 0x00ff_ffff == 0x0000_ff00), "{:x}", pixels[0]);
        device::destroy_device(&mut gx, &mut dev);
    }

    /// Blit with a colour key on the device: the keyed texel keeps the destination's pixels.
    #[test]
    fn device_keyed_blit_discards_the_key() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let source_desc = GxSurfaceDesc {
            dwFlags: (GXSD_WIDTH | GXSD_HEIGHT | GXSD_CKSRCBLT) as _,
            dwWidth: 2,
            dwHeight: 1,
            ddsCaps: GxSCaps { dwCaps: GXSCAPS_TEXTURE as _, dwCaps2: 0 },
            ddckCKSrcBlt: GxColorKey { dwColorSpaceLowValue: 0x00ff00ff, dwColorSpaceHighValue: 0 },
            ..Default::default()
        };
        let source = directdraw::create_surface(&mut gx, &dd, &source_desc).unwrap();
        gx.for_cpu_write(source);
        gx.m(source).write_pixel(0, 0, 0x00ff00ff);
        gx.m(source).write_pixel(1, 0, 0x0000ff00);
        let dst = target(&mut gx, &dd, 2, 1);
        let rect = Rect::new(0, 0, 2, 1);
        gx.blit(dst, &rect, None, None, BlitMode::Fill, Some([0.0, 0.0, 1.0, 1.0]), 0.0, false);
        gx.blit(dst, &rect, Some(source), Some(&rect), BlitMode::Keyed, None, 0.0, false);
        gx.submit();
        let pixels = lock_read(&mut gx, dst);
        assert_eq!(pixels[0] & 0x00ff_ffff, 0x0000_00ff, "keyed: blue kept");
        assert_eq!(pixels[1] & 0x00ff_ffff, 0x0000_ff00);
    }

    #[test]
    fn device_scaled_target_round_trips_through_the_cpu() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        gx.plat.pixels = Some((16, 16));
        let dd = DirectDraw { mode_width: 8, mode_height: 8, ..DirectDraw::new(&DisplayInfo::default()) };
        let id = target(&mut gx, &dd, 8, 8);
        assert_eq!(gx.s(id).scale, 2.0);
        assert_eq!(gx.s(id).tex_width(), 16);
        gx.blit(id, &Rect::new(0, 0, 8, 8), None, None, BlitMode::Fill, Some([0.0, 1.0, 0.0, 1.0]), 0.0, false);
        gx.submit();
        let pixels = lock_read(&mut gx, id);
        assert!(pixels.iter().all(|p| *p & 0x00ff_ffff == 0x0000_ff00), "{:x}", pixels[0]);
    }

    /// The game on WARP: textures made, drawn with and destroyed every frame (DrawText's temporaries, the window image)
    /// while the CPU outruns the GPU. Each submission keeps its dropped bind groups until the GPU finishes it, so without
    /// a bound on the submissions in flight the live bind groups grew to DX12's 2048 shader-visible samplers and
    /// `create_bind_group` failed ("Not enough memory left"). The live count must stay within the bound.
    #[test]
    fn device_dropped_bind_groups_stay_bounded_when_the_gpu_lags() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        // a large target: each stretched blit is slow on a software adapter, so the CPU gets ahead
        let dst = target(&mut gx, &dd, 1024, 1024);
        let desc = GxSurfaceDesc {
            dwFlags: (GXSD_WIDTH | GXSD_HEIGHT) as _,
            dwWidth: 32,
            dwHeight: 32,
            ddsCaps: GxSCaps { dwCaps: GXSCAPS_TEXTURE as _, dwCaps2: 0 },
            ..Default::default()
        };
        let (source, whole) = (Rect::new(0, 0, 32, 32), Rect::new(0, 0, 1024, 1024));
        gx.blit(dst, &whole, None, None, BlitMode::Fill, Some([0.0, 0.0, 0.0, 1.0]), 0.0, false);
        gx.submit();
        let base = gx.backend.live();
        const PER_FRAME: usize = 24;
        let (mut peak, mut peak_in_flight) = (0isize, 0usize);
        for frame in 0..150u32 {
            let mut ids = Vec::new();
            for i in 0..PER_FRAME as u32 {
                let id = directdraw::create_surface(&mut gx, &dd, &desc).unwrap();
                gx.for_cpu_write(id);
                gx.m(id).write_pixel(0, 0, frame << 8 | i);
                gx.blit(dst, &whole, Some(id), Some(&source), BlitMode::Copy, None, 0.0, false);
                ids.push(id);
            }
            for id in ids {
                gx.release(id);
            }
            gx.submit();
            let live = gx.backend.live();
            assert_eq!(live.cached_groups, base.cached_groups, "a destroyed texture's bind groups are dropped");
            peak = peak.max(live.bind_groups);
            peak_in_flight = peak_in_flight.max(live.in_flight);
        }
        eprintln!(
            "live bind groups: base {}, peak {peak}; submissions in flight: peak {peak_in_flight}",
            base.bind_groups
        );
        assert!(peak_in_flight <= MAX_SUBMISSIONS_IN_FLIGHT, "{peak_in_flight} submissions in flight");
        let bound = base.bind_groups + (PER_FRAME * (MAX_SUBMISSIONS_IN_FLIGHT + 1)) as isize;
        assert!(peak <= bound, "{peak} live bind groups (bound {bound})");
        // A full queue on WARP can take longer than GPU_WAIT_MS to drain even with steady progress.
        // Wait for the oldest submission each time, just as submit does when it hits the bound.
        while let Some(oldest) = gx.backend.in_flight.front().cloned() {
            let pending = gx.backend.in_flight.len();
            gx.backend.wait_for(&oldest);
            assert!(
                gx.backend.in_flight.len() < pending,
                "GPU made no progress in {GPU_WAIT_MS} ms with {pending} submissions pending"
            );
        }
        let status = gx.backend.core().device.poll(PollType::Poll).expect("final GPU poll");
        assert!(status.is_queue_empty(), "GPU still busy after the last submission");
        assert_eq!(gx.backend.live().bind_groups, base.bind_groups);
        assert_eq!(gx.backend.live().textures, base.textures);
    }

    /// A present waits for the work of the frame before the previous one.
    #[test]
    fn presents_keep_at_most_two_frames_in_flight() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let dst = target(&mut gx, &dd, 512, 512);
        for _ in 0..20 {
            gx.blit(
                dst,
                &Rect::new(0, 0, 512, 512),
                None,
                None,
                BlitMode::Fill,
                Some([1.0, 0.0, 0.0, 1.0]),
                0.0,
                false,
            );
            gx.submit();
            // what swap_present does after the present (no window here)
            gx.backend.frame_presented();
            assert!(gx.backend.frames.len() <= MAX_FRAMES_IN_FLIGHT);
            assert!(gx.backend.live().in_flight <= MAX_FRAMES_IN_FLIGHT);
        }
        assert!(!gx.backend.wait_timed_out);
    }

    fn near_rgb(a: u32, b: u32, tol: u8) -> bool {
        (0..24)
            .step_by(8)
            .all(|shift| (((a >> shift) & 0xff) as i32 - ((b >> shift) & 0xff) as i32).abs() <= i32::from(tol))
    }

    fn pixel_projection(w: f32, h: f32) -> GxMatrix {
        let mut p = GxMatrix::identity();
        p.m[0] = 2.0 / w;
        p.m[12] = -1.0;
        p.m[5] = -2.0 / h;
        p.m[13] = 1.0;
        p
    }

    fn write_std_vertex(
        vb: &mut device::VertexBuffer,
        idx: u8,
        pos: [f32; 3],
        norm: [f32; 3],
        color: u32,
        uv: [f32; 2],
    ) {
        let v = &mut vb.vertices[idx as usize * 36..][..36];
        v[0..4].copy_from_slice(&pos[0].to_le_bytes());
        v[4..8].copy_from_slice(&pos[1].to_le_bytes());
        v[8..12].copy_from_slice(&pos[2].to_le_bytes());
        v[12..16].copy_from_slice(&norm[0].to_le_bytes());
        v[16..20].copy_from_slice(&norm[1].to_le_bytes());
        v[20..24].copy_from_slice(&norm[2].to_le_bytes());
        v[24..28].copy_from_slice(&color.to_le_bytes());
        v[28..32].copy_from_slice(&uv[0].to_le_bytes());
        v[32..36].copy_from_slice(&uv[1].to_le_bytes());
    }

    /// Textured, vertex-coloured 2D quad with pixel-centre projection (ported from `tools/gx_test`).
    #[test]
    fn device_textured_vertex_colored_quad_and_pixel_centres() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let id = target(&mut gx, &dd, 64, 64);
        let fill = [0x33 as f32 / 255.0, 0x66 as f32 / 255.0, 0x99 as f32 / 255.0, 1.0];
        gx.blit(id, &Rect::new(0, 0, 64, 64), None, None, BlitMode::Fill, Some(fill), 0.0, false);

        let tex_desc = GxSurfaceDesc {
            dwFlags: (GXSD_WIDTH | GXSD_HEIGHT) as _,
            dwWidth: 16,
            dwHeight: 16,
            ddsCaps: GxSCaps { dwCaps: GXSCAPS_TEXTURE as _, dwCaps2: 0 },
            ..Default::default()
        };
        let tex = directdraw::create_surface(&mut gx, &dd, &tex_desc).unwrap();
        gx.for_cpu_write(tex);
        for y in 0..16 {
            for x in 0..16 {
                gx.m(tex).write_pixel(x, y, 0xff00_ff00);
            }
        }

        let mut dev = directdraw::create_device(&mut gx, id);
        dev.set_transform(GXTS_WORLD, &GxMatrix::identity());
        dev.set_transform(GXTS_VIEW, &GxMatrix::identity());
        dev.set_transform(GXTS_PROJECTION, &pixel_projection(64.0, 64.0));
        dev.set_render_state(GXRS_LIGHTING as u32, 0);
        dev.set_render_state(GXRS_ZENABLE as u32, 0);
        dev.set_render_state(GXRS_CULLMODE as u32, 1); // GXCULL_NONE
        device::set_texture(&mut gx, &mut dev, 0, Some(tex));
        dev.set_stage_state(0, GXTSS_COLOROP as u32, u64::from(GXTOP_MODULATE));
        dev.set_stage_state(0, GXTSS_COLORARG1 as u32, u64::from(GXTA_TEXTURE));
        dev.set_stage_state(0, GXTSS_COLORARG2 as u32, 0); // GXTA_DIFFUSE

        let mut vb = device::VertexBuffer::new(GXFVF_XYZ | GXFVF_NORMAL | GXFVF_DIFFUSE | GXFVF_TEX1, 4);
        let q = [[40.0f32, 40.0], [60.0, 40.0], [40.0, 60.0], [60.0, 60.0]];
        for (i, xy) in q.iter().enumerate() {
            write_std_vertex(
                &mut vb,
                i as u8,
                [xy[0], xy[1], 0.5],
                [0.0, 0.0, -1.0],
                0xff80_80ff,
                [(i & 1) as f32, (i >> 1) as f32],
            );
        }
        let indices = [0u16, 1, 2, 2, 1, 3];
        assert_eq!(device::draw(&mut gx, &mut dev, GXPT_TRIANGLELIST, Some(&vb), 0, 4, Some(&indices)), GX_OK);
        gx.submit();

        let pixels = lock_read(&mut gx, id);
        let at = |x: usize, y: usize| pixels[y * 64 + x] & 0x00ff_ffff;
        assert!(near_rgb(at(50, 50), 0x008000, 2), "quad got {:06x}", at(50, 50));
        assert_eq!(at(39, 50), 0x336699, "left of quad edge");
        assert_ne!(at(40, 50), 0x336699, "on quad left edge");
        device::destroy_device(&mut gx, &mut dev);
    }

    /// Depth buffer keeps the near quad when a far quad is drawn after it (ported from `tools/gx_test`).
    #[test]
    fn device_depth_test_keeps_near_quad() {
        let _device = device_lock();
        let Some(mut gx) = try_start() else { return };
        let dd = DirectDraw::new(&DisplayInfo::default());
        let id = target(&mut gx, &dd, 64, 64);
        let z_desc = GxSurfaceDesc {
            dwFlags: (GXSD_WIDTH | GXSD_HEIGHT | GXSD_PIXELFORMAT) as _,
            dwWidth: 64,
            dwHeight: 64,
            ddsCaps: GxSCaps { dwCaps: GXSCAPS_ZBUFFER as _, dwCaps2: 0 },
            ddpfPixelFormat: GxPixelFormat { dwFlags: GXPF_ZBUFFER as _, dwRGBBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let z = directdraw::create_surface(&mut gx, &dd, &z_desc).unwrap();
        assert_eq!(gx.add_attached(id, z), GX_OK);

        let mut dev = directdraw::create_device(&mut gx, id);
        dev.set_transform(GXTS_WORLD, &GxMatrix::identity());
        dev.set_transform(GXTS_VIEW, &GxMatrix::identity());
        dev.set_transform(GXTS_PROJECTION, &pixel_projection(64.0, 64.0));
        dev.set_render_state(GXRS_LIGHTING as u32, 0);
        dev.set_render_state(GXRS_CULLMODE as u32, 1); // GXCULL_NONE
        dev.set_render_state(GXRS_ZENABLE as u32, 1);
        dev.set_render_state(GXRS_ZWRITEENABLE as u32, 1);
        dev.set_render_state(GXRS_ZFUNC as u32, u64::from(GXCMP_LESSEQUAL));
        dev.set_stage_state(0, GXTSS_COLOROP as u32, u64::from(GXTOP_DISABLE));
        assert_eq!(device::clear(&mut gx, &mut dev, None, GXCLEAR_ZBUFFER, 0, 1.0), GX_OK);

        let mut vb = device::VertexBuffer::new(GXFVF_XYZ | GXFVF_NORMAL | GXFVF_DIFFUSE | GXFVF_TEX1, 8);
        let q = [[2.0f32, 40.0], [22.0, 40.0], [2.0, 60.0], [22.0, 60.0]];
        for (k, (depth, color)) in [(0.2f32, 0xffff_0000u32), (0.8, 0xff00_00ff)].into_iter().enumerate() {
            for (i, xy) in q.iter().enumerate() {
                write_std_vertex(
                    &mut vb,
                    (k * 4 + i) as u8,
                    [xy[0], xy[1], depth],
                    [0.0, 0.0, -1.0],
                    color,
                    [0.0, 0.0],
                );
            }
        }
        let indices = [0u16, 1, 2, 2, 1, 3];
        assert_eq!(device::draw(&mut gx, &mut dev, GXPT_TRIANGLELIST, Some(&vb), 0, 4, Some(&indices)), GX_OK);
        assert_eq!(device::draw(&mut gx, &mut dev, GXPT_TRIANGLELIST, Some(&vb), 4, 4, Some(&indices)), GX_OK);
        gx.submit();

        let pixels = lock_read(&mut gx, id);
        assert_eq!(pixels[50 * 64 + 10] & 0x00ff_ffff, 0x00ff_0000);
        device::destroy_device(&mut gx, &mut dev);
    }

    #[test]
    fn fake_platform_is_exercised_elsewhere() {
        // documents why `FakePlatform` is imported: the device tests use `PlatformBase`, the logic tests the fake
        let _ = FakePlatform::default();
    }
}
