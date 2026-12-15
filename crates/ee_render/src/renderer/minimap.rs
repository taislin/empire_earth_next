//! Minimap GPU texture (R3.8): uploads the composited terrain + unit/fog cell overlay into a persistent
//! `wgpu::Texture` and optionally composites the 4-edge camera viewport trapezoid on the GPU.
//!
//! Exposes a clean read/view API on [`MinimapGpu`] (and via [`super::Renderer::minimap`]) so the iced HUD's
//! `MinimapSource::GpuTexture` seam can bind it directly without touching `hud.rs`.

use wgpu::util::DeviceExt;

const TRAPEZOID_SHADER: &str = r#"
@vertex
fn vs(@location(0) position: vec2<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(position, 0.0, 1.0);
}

@fragment
fn fs() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
}
"#;

/// CPU description of one minimap frame (tested without a device).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MinimapDesc {
    pub width: u32,
    pub height: u32,
    /// Top-down RGBA8 pixels (`width * height * 4` bytes): terrain + unit/fog cell overlay.
    pub pixels: Vec<u8>,
    /// Four camera viewport trapezoid edges `[x0, y0, x1, y1]` in normalized `[0..1]` minimap coordinates.
    pub camera_lines: [[f32; 4]; 4],
    /// Whether to composite the white camera viewport trapezoid onto the GPU texture.
    pub show_camera_lines: bool,
    /// Monotonic revision (or content hash) used to skip redundant GPU uploads when unchanged.
    pub revision: u64,
}

impl MinimapDesc {
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.pixels.len() == (self.width as usize).saturating_mul(self.height as usize).saturating_mul(4)
    }

    /// Converts the 4 normalized `[0..1]` camera trapezoid edges to 8 clip-space `LineList` vertices (`[-1..1]`, y up).
    pub fn trapezoid_vertices(&self) -> [[f32; 2]; 8] {
        let to_clip = |x: f32, y: f32| [x * 2.0 - 1.0, 1.0 - y * 2.0];
        let mut out = [[0.0f32; 2]; 8];
        for (i, &[x0, y0, x1, y1]) in self.camera_lines.iter().enumerate() {
            out[i * 2] = to_clip(x0, y0);
            out[i * 2 + 1] = to_clip(x1, y1);
        }
        out
    }

    /// Deterministic FNV-1a 64-bit content hash over dimensions, pixels, and camera trapezoid.
    pub fn content_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mix = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= b as u64;
                *h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        mix(&mut h, &self.width.to_le_bytes());
        mix(&mut h, &self.height.to_le_bytes());
        mix(&mut h, &[u8::from(self.show_camera_lines)]);
        for line in &self.camera_lines {
            for v in line {
                mix(&mut h, &v.to_bits().to_le_bytes());
            }
        }
        mix(&mut h, &self.pixels);
        h
    }
}

/// Persistent GPU minimap texture owned by [`super::Renderer`].
#[derive(Default)]
pub struct MinimapGpu {
    texture: Option<wgpu::Texture>,
    view: Option<wgpu::TextureView>,
    size: (u32, u32),
    uploaded_revision: u64,
    camera_lines: [[f32; 4]; 4],
    show_camera_lines: bool,
    line_pipeline: Option<wgpu::RenderPipeline>,
}

impl MinimapGpu {
    /// Uploads `desc` to the GPU texture when its revision or dimensions changed, and composites the camera
    /// trapezoid lines on the GPU when `desc.show_camera_lines` is true. Returns `true` when an upload ran.
    pub fn upload(&mut self, desc: &MinimapDesc, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        if !desc.is_valid() {
            return false;
        }
        let target_size = (desc.width, desc.height);
        if self.texture.is_some() && self.size == target_size && self.uploaded_revision == desc.revision {
            return false;
        }
        if self.texture.is_none() || self.size != target_size {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("renderer minimap"),
                size: wgpu::Extent3d { width: desc.width, height: desc.height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.texture = Some(tex);
            self.view = Some(view);
            self.size = target_size;
        }
        let tex = self.texture.as_ref().expect("texture created");
        queue.write_texture(
            tex.as_image_copy(),
            &desc.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(desc.width * 4),
                rows_per_image: Some(desc.height),
            },
            wgpu::Extent3d { width: desc.width, height: desc.height, depth_or_array_layers: 1 },
        );
        if desc.show_camera_lines {
            let pipeline = self.ensure_line_pipeline(device).clone();
            let verts = desc.trapezoid_vertices();
            let bytes: Vec<u8> = verts.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
            let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("minimap trapezoid vb"),
                contents: &bytes,
                usage: wgpu::BufferUsages::VERTEX,
            });
            let view = self.view.as_ref().expect("view created");
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("minimap trapezoid"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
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
                pass.draw(0..8, 0..1);
            }
            queue.submit(Some(encoder.finish()));
        }
        self.uploaded_revision = desc.revision;
        self.camera_lines = desc.camera_lines;
        self.show_camera_lines = desc.show_camera_lines;
        true
    }

    fn ensure_line_pipeline(&mut self, device: &wgpu::Device) -> &wgpu::RenderPipeline {
        self.line_pipeline.get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("minimap trapezoid shader"),
                source: wgpu::ShaderSource::Wgsl(TRAPEZOID_SHADER.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("minimap trapezoid pipeline"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    }],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::LineList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        })
    }

    /// Underlying `wgpu::Texture` (ready for `iced_wgpu` / `MinimapSource::GpuTexture` binding).
    pub fn texture(&self) -> Option<&wgpu::Texture> {
        self.texture.as_ref()
    }

    /// `wgpu::TextureView` for shader sampling or UI image binding.
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.view.as_ref()
    }

    /// Dimensions `(width, height)` of the uploaded GPU texture (`(0, 0)` before first upload).
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Revision of the currently uploaded GPU texture.
    pub fn revision(&self) -> u64 {
        self.uploaded_revision
    }

    /// Latest camera viewport trapezoid lines and visibility flag.
    pub fn camera_lines(&self) -> ([[f32; 4]; 4], bool) {
        (self.camera_lines, self.show_camera_lines)
    }

    /// Explicit GPU-to-CPU RGBA8 readback (used by pixel tests and fallback bridges).
    pub fn readback_rgba(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(u32, u32, Vec<u8>)> {
        let tex = self.texture.as_ref()?;
        let (w, h) = self.size;
        let rgba = super::capture::read_texture(device, queue, tex)?;
        Some((w, h, rgba))
    }
}
