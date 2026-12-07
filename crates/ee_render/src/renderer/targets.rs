//! What a pass draws into: the frame's colour and depth targets on the device.
//!
//! For now (R2-R3) the targets are GX's back buffer and its depth buffer, handed to the renderer between GX's own
//! submissions (`gx::ffi::draw_into_frame`); the renderer owns them once GX is gone (R4).

/// The device, the frame's views and their size.
pub struct FrameTargets<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub color: &'a wgpu::TextureView,
    pub color_format: wgpu::TextureFormat,
    pub depth: Option<&'a wgpu::TextureView>,
    /// the targets' size in texels
    pub physical: (u32, u32),
    /// the frame's size in the game's pixels (smaller under a render scale)
    pub logical: (u32, u32),
}

/// The depth format of the frame's depth target (GX's z buffers).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
