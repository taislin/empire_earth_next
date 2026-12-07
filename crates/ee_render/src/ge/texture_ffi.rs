//! The C ABI of the pixel formats (`pixel.rs`; 'Graphics Engine.cpp' forwards `GEPackColor` and `GEUnpack*`) and of
//! `GETextureSet`'s and `GEMaterial`'s logic (`texture.rs`; `GETexture` is the whole object of `texobj_tex.rs`, which
//! stores a decoded frame into a surface itself: `GEStoreFrame`).

use crate::ge::pixel;

/// `GEPackColor(format, color, alpha)` with the colour's channels.
pub fn ee_ge_pack_color_float(format: u32, red: f32, green: f32, blue: f32, alpha: f32) -> u32 {
    pixel::pack_float(format, red, green, blue, alpha)
}
