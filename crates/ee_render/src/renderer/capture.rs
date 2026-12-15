//! The capture hook's read-back: a colour texture's texels, top row first, 4 bytes each in the texture's own
//! channel order (BGRA for the frame's targets). The pass tests use it; the fixture's `frame.bmp` moves to it when GX
//! goes (R4: GX's `test_read_frame` reads the same targets until then).

use std::sync::mpsc;

/// Reads `texture` (one mip level, 4 bytes a texel) back; None when the map fails.
pub fn read_texture(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Option<Vec<u8>> {
    let (width, height) = (texture.width(), texture.height());
    let row = width * 4;
    let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("renderer capture"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result.is_ok());
    });
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    if !receiver.recv().ok()? {
        return None;
    }
    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((row * height) as usize);
    for y in 0..height as usize {
        out.extend_from_slice(&mapped[y * padded as usize..][..row as usize]);
    }
    drop(mapped);
    buffer.unmap();
    Some(out)
}
