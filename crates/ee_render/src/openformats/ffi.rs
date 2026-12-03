//! Decoded PNG texture accessors for `ee_render::ge`.

use ee_base::png::PngTexture;

/// A texture's size and frame count (`ee_of_texture_info`).
#[repr(C)]
pub struct EeOfTextureInfo {
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
}

/// One frame (`ee_of_texture_frame`): `width` x `height` pixels, top row first, `channels` (3 or 4) bytes per
/// pixel, R, G, B(, A); `pixels` borrows from the texture.
#[repr(C)]
pub struct EeOfTextureFrame {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub pixels: *const u8,
}

/// The texture's size and frame count.
///
/// # Safety
/// `texture` came from `ee_of_find_texture` and is live; `out` is valid for writing.
pub unsafe fn ee_of_texture_info(texture: *const PngTexture, out: *mut EeOfTextureInfo) {
    // SAFETY: the function's contract
    let t = unsafe { &*texture };
    crate::gx::compressed::set_pending(texture as usize);
    let info = EeOfTextureInfo { width: t.width, height: t.height, frame_count: t.frames.len() as u32 };
    // SAFETY: the function's contract
    unsafe { *out = info };
}

/// Frame `index` (below the frame count).
///
/// # Safety
/// `texture` is live; `out` is valid for writing.
pub unsafe fn ee_of_texture_frame(texture: *const PngTexture, index: u32, out: *mut EeOfTextureFrame) {
    // SAFETY: the function's contract
    let f = unsafe { &(&*texture).frames[index as usize] };
    let view = EeOfTextureFrame { width: f.width, height: f.height, channels: f.channels, pixels: f.pixels.as_ptr() };
    // SAFETY: the function's contract
    unsafe { *out = view };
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
