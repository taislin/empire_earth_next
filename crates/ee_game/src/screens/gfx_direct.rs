//! The screens' graphics thread calls answered in Rust (LLE/UI round 8; were `ee_screenscpp_*` shims of
//! EEUserInterface.cpp on `gGraphics` and the render objects): the render objects' list, the UI's render object, the
//! posts (fade in, screenshot, pause, resume).

use crate::gamecpp::globals::get;
use crate::rts::render_objects as ro;

/// `gGraphics`.
pub fn graphics() -> usize {
    get!(gGraphics) as usize
}

/// `gGraphics->PostClearRenderObjects()`.
pub fn clear_render_objects() {
    ro::post_clear();
}

/// `gGraphics->PostPushRenderObject(gU56534C)` (the UI's render object).
pub fn push_ui_render_object() {
    ro::post_push(ro::USER_INTERFACE);
}

/// `EEPostGraphicsAll()`: the game's render objects posted, the UI's last.
pub fn post_graphics_all() {
    crate::gamecpp::render_object::ee_gamecpp_ro_post_render_objects(true);
}

/// `gGraphics->PostFadeIn(value)`.
pub fn fade_in(value: u32) {
    ro::post_fade_in(value);
}

/// `gGraphics->PostScreenShot(capture)` (message 0x505).
pub fn capture_post(capture: usize) {
    ro::post(0x505, capture);
}

/// `gGraphics->PostPause()` (its result ignored).
pub fn post_pause() {
    uim_post_pause();
}

/// `gGraphics->PostPause() == kErrorOK`.
pub fn uim_post_pause() -> bool {
    let graphics = get!(gGraphics);
    // SAFETY: gGraphics is live while the UI pauses it
    unsafe { crate::rts::graphics::ee_rts_graphics_post_pause(graphics) == 0 }
}

/// `gGraphics->PostResume()`.
pub fn post_resume() {
    let graphics = get!(gGraphics);
    // SAFETY: as `uim_post_pause`
    unsafe { crate::rts::graphics::ee_rts_graphics_post_resume(graphics) }
}

/// `gGraphics->PostSetRasterizer(gRasterizer, screen)` (message 0x407).
pub fn post_set_rasterizer(screen: i32) {
    let (graphics, rasterizer) = (get!(gGraphics), get!(gRasterizer) as usize);
    // SAFETY: as `uim_post_pause`
    unsafe { crate::rts::graphics::post(graphics, 0x407, rasterizer, screen as u32 as usize) };
}

/// `gGraphics->PostReleaseScene()` (message 0x504).
pub fn release_scene() {
    ro::post(0x504, 0);
}

/// `EEGraphics::PostMessage50AAndWait` on gGraphics.
pub fn wait_50a() {
    crate::gamecpp::render_to::ee_gamecpp_gfx_post_50a_and_wait(get!(gGraphics));
}
