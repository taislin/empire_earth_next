//! The skeleton's own pass: flat screen-space quads blended over the frame by their alpha. It shows a pass's
//! shape (its few states: one pipeline per target format, alpha blending, no depth) for the R3 passes to follow,
//! and the pixel tests drive the targets through it.

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use super::frame::FrameDesc;
use super::targets::FrameTargets;

const SHADER: &str = r#"
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>) -> Out {
    var out: Out;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

/// The quad pass: its pipelines by target format.
#[derive(Default)]
pub struct QuadPass {
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

impl QuadPass {
    fn pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        self.pipelines.entry(format).or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("renderer quads"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("renderer quads"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                    }],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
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
            })
        })
    }

    /// Draws the frame's quads over the colour target; the number of draw calls (0 or 1).
    pub fn draw(&mut self, frame: &FrameDesc, targets: &FrameTargets<'_>) -> u64 {
        let vertices = frame.quad_vertices();
        if vertices.is_empty() {
            return 0;
        }
        let pipeline = self.pipeline(targets.device, targets.color_format).clone();
        let bytes: Vec<u8> = vertices.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let buffer = targets.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("renderer quads"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut encoder = targets.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("renderer quads"),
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
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        targets.queue.submit(Some(encoder.finish()));
        1
    }
}
