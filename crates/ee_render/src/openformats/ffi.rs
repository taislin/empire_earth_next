//! Decoded PNG texture accessors for `ee_render::ge`.

use ee_base::png::PngTexture;

/// A texture's size and frame count (`ee_of_texture_info`).
pub struct EeOfTextureInfo {
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
}

/// One frame (`ee_of_texture_frame`): `width` x `height` pixels, top row first, `channels` (3 or 4) bytes per
/// pixel, R, G, B(, A); `pixels` borrows from the texture.
pub struct EeOfTextureFrame {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub pixels: *const u8,
}

/// The texture's size and frame count.
pub fn ee_of_texture_info(texture: &PngTexture) -> EeOfTextureInfo {
    crate::gx::compressed::set_pending(texture as *const PngTexture as usize);
    EeOfTextureInfo { width: texture.width, height: texture.height, frame_count: texture.frames.len() as u32 }
}

/// Frame `index` (below the frame count).
pub fn ee_of_texture_frame(texture: &PngTexture, index: u32) -> EeOfTextureFrame {
    let f = &texture.frames[index as usize];
    EeOfTextureFrame { width: f.width, height: f.height, channels: f.channels, pixels: f.pixels.as_ptr() }
}

/// Frees a texture from `ee_of_find_texture`.
///
/// # Safety
/// `texture` came from `ee_of_find_texture` (or is null) and is freed once.
pub unsafe fn ee_of_texture_free(texture: *mut PngTexture) {
    if !texture.is_null() {
        crate::gx::compressed::forget(texture as usize);
        // SAFETY: the function's contract
        drop(unsafe { Box::from_raw(texture) });
    }
}
