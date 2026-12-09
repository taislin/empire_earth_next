//! The units' render object's own bodies (was EEROUnits.cpp): the media's load and release (the bar rhombi, the line
//! batch, then ee_gfx ro_units.rs' textures and models), the frame's draws over the render lists' view (the models
//! and rings, then the labels), and the raster table's bar, screen-line and label entries. Each C++ call or member is
//! a case of EEROUnits.cpp's `EERoUnitsOp`; the passes themselves are ee_gfx's (units_lists.rs, ro_units.rs).
//!
//! Only a game with a window runs these (the tour, gates.sh): EE-SIM draws nothing.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use ee_base::math::types::GeRectangle;
use ee_render::gfx::effects::EeGfxColor;
use ee_render::gfx::raster::{EeGfxRaster, EeGfxScreenLine};
use ee_render::gfx::rfil::EeGfxRfilFrame;
use ee_render::gfx::ro_units::{ee_gfx_ro_units_load, ee_gfx_ro_units_release, EeGfxUnitsScene};

/// `gUnitPanelActive` (0x5297a0): the current player has a selection or a viewed unit (EEROUserInterface's
/// FrameStarting sets it; the units' scene and the UI's z-buffer clears read it).
pub static RU_UNIT_PANEL_ACTIVE: AtomicBool = AtomicBool::new(false);

/// The rasterizer as the Rust draws call it (`gEERustRaster`, EERenderObject.cpp).
pub fn raster() -> &'static EeGfxRaster {
    super::ro_raster::ee_gamecpp_ro_raster()
}

/// The render lists as ee_gfx reads them in place (ro_lists.rs' view, valid until the next fill).
pub fn lists_view() -> EeGfxRfilFrame {
    // SAFETY: a plain record of pointers and counts (C++'s `= {}`)
    let mut frame: EeGfxRfilFrame = unsafe { super::mem_zeroed() };
    super::ro_lists::view(&mut frame);
    frame
}

/// The raster table's `bar_set`: the bar rhombus `which` (0 the fill, 1 its back) given a rectangle and four
/// vertex colours, each kept when null.
pub fn ee_gamecpp_ru_bar_set(which: u32, rect: *const GeRectangle, colors: *const EeGfxColor) {
    let r = if rect.is_null() { None } else { Some(*super::records::ref_of(rect)) };
    let cs = if colors.is_null() {
        None
    } else {
        let s = super::slice_from_raw(colors, 4);
        Some([s[0], s[1], s[2], s[3]])
    };
    if let Some(slot) = ee_render::renderer::world2d::BarSlot::from_index(which) {
        super::ro_models::bar_set(slot, r, cs);
    }
}

/// The raster table's `screen_lines`: `count` lines of the batch in the line texture from u `start_u` to `end_u`,
/// drawn as one batch.
///
/// # Safety
/// `lines` holds `count` (at most 64) lines.
pub fn ee_gamecpp_ru_screen_lines(lines: &[EeGfxScreenLine], start_u: f32, end_u: f32) -> i32 {
    super::ro_models::record_placement_lines(lines, start_u, end_u);
    0
}

/// The raster table's `label`: a transparent centred text in the labels' font (`font` 0 the default, 1 Tahoma 12,
/// 2 Tahoma 16) and `color` at (`x`, `y`), drawn clipped by the targets ee_gfx gives for its height: the main game
/// form's `view` and `strip`, or the scenario editor's `view`.
#[allow(clippy::too_many_arguments)]
pub fn ee_gamecpp_ru_label(
    text: *const u8,
    x: f32,
    y: f32,
    color: EeGfxColor,
    font: u32,
    view: *const GeRectangle,
    strip: *const GeRectangle,
    bottom: f32,
) {
    let free_camera = crate::gamecpp::globals::get!(gFreeCamera);
    let text_bytes = super::cstr_bytes(text.cast());
    let est_height = match font {
        1 => 12.0,
        2 => 16.0,
        _ => 10.0,
    };
    let targets =
        ee_render::gfx::units::label_targets(y, if free_camera { 0.0 } else { est_height }, bottom, free_camera);
    let mut clips = Vec::with_capacity(2);
    if targets & 1 != 0 || targets & 4 != 0 {
        clips.push(*super::records::ref_of(view));
    }
    if targets & 2 != 0 {
        clips.push(*super::records::ref_of(strip));
    }
    super::ro_models::record_label(text_bytes, x, y, [color.red, color.green, color.blue], font as u8, &clips);
}

/// The units' pass of the effects: queue 3 (`DrawPass5`), batched per texture.
fn ru_units_effects(_: *mut c_void) {
    // Flush any R3.7 unit/object bars recorded right before effects pass 5.
    #[cfg(not(test))]
    crate::rts::frame::flush_world2d();
    // SAFETY: the graphics thread's frame
    super::effect_queues_draw(5);
}

/// The frame's render lists drawn by ee_gfx (the models and rings, or the labels) with the scene's settings.
pub fn ee_gamecpp_ru_draw(labels: bool) {
    let frame = lists_view();
    // SAFETY: the address of gU4E9330 (a float)
    let grid_phase = super::globals::get!(gU4E9330);
    let scene = EeGfxUnitsScene {
        context: std::ptr::null_mut(),
        viewport: super::rast::frame_viewport() as *const _,
        orthographic: super::orthographic(),
        cinematic: super::ro_views::snapshot().in_cinematic,
        collision_spheres: super::records::g_fields().mShowCollisionSpheres,
        interpolate_frames: super::global_objects::with_pref(|p| p.mAnimationSmoothing),
        model_detail: super::global_objects::with_pref(|p| p.mModelDetail),
        free_camera: crate::gamecpp::globals::get!(gFreeCamera),
        panel_active: RU_UNIT_PANEL_ACTIVE.load(Ordering::Relaxed),
        grid_phase,
        camera_yaw: super::render_object::camera_yaw(),
        window_width: super::gfxops_direct::window_size(false),
        window_height: super::gfxops_direct::window_size(true),
        units: &[],
        objects: &[],
        units0: &[],
        units1: &[],
        selected_units: &[],
        objects0: &[],
        objects1: &[],
        selected_objects: &[],
        selected_unit: 0,
        selected_object: 0,
        ghosts: &[],
        debug_unit: 0,
        debug_text: &[],
        draw_effects: ru_units_effects,
        models: super::ro_models::scene_models,
    };
    super::gfxops_direct::draw_unit_lists(raster(), &frame, scene, labels);
}

/// EEROUnits::FrameDone: the unit labels (not in cinematics), then the effects' pass 3.
pub fn ee_gamecpp_ru_frame_done() {
    if !super::ro_views::snapshot().in_cinematic {
        ee_gamecpp_ru_draw(true);
    }
    // SAFETY: the graphics thread's frame
    super::effect_queues_draw(3);
    // Flush any R3.7 floating labels (unit labels + queue 3 EEE3DGoal text).
    #[cfg(not(test))]
    crate::rts::frame::flush_world2d();
}

/// EEROUnits::LoadMedia: ee_gfx's textures and models (the ring segments by the model detail).
pub fn ee_gamecpp_ru_load_media() {
    // SAFETY: the raster table
    ee_gfx_ro_units_load(raster(), super::global_objects::with_pref(|p| p.mModelDetail));
}

/// EEROUnits::ReleaseMedia: ee_gfx's textures, ring and selection models.
pub fn ee_gamecpp_ru_release_media() {
    // SAFETY: the raster table
    ee_gfx_ro_units_release(raster());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_set_keeps_what_is_null() {
        // nothing to set: no C++ call (a host call in a test panics)
        ee_gamecpp_ru_bar_set(0, std::ptr::null(), std::ptr::null());
        assert!(!RU_UNIT_PANEL_ACTIVE.load(Ordering::Relaxed));
    }

    #[test]
    fn the_lists_view_reads_the_rust_pools() {
        // the pools are Rust's (ro_lists.rs): an unfilled frame has none used, the pools in place
        let f = lists_view();
        assert_eq!((f.units_used, f.shadows_used, f.ghosts.count, f.lines.count, f.picked_ids.count), (0, 0, 0, 0, 0));
        assert!(!f.units.is_null() && !f.shadows.is_null());
    }
}
