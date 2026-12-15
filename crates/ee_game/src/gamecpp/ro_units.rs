//! The units' render object's own bodies (was EEROUnits.cpp): the media's load and release (the bar rhombi, the line
//! batch, then ee_gfx ro_units.rs' textures and models), the frame's draws over the render lists' view (the models
//! and rings, then the labels), and the opacity host. Each C++ call or member is
//! a case of EEROUnits.cpp's `EERoUnitsOp`; the passes themselves are ee_gfx's (units_lists.rs, ro_units.rs).
//!
//! Only a game with a window runs these (the tour, gates.sh): EE-SIM draws nothing.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use ee_base::math::types::Ge3DPoint;
use ee_render::gfx::fill::EeGfxOpacityHost;
use ee_render::gfx::rfil::EeGfxRfilFrame;
use ee_render::gfx::ro_units::{ee_gfx_ro_units_load, ee_gfx_ro_units_release, EeGfxUnitsScene};

use super::ro_raster::ee_gamecpp_ro_raster as raster;
use super::P;

/// `gUnitPanelActive` (0x5297a0): the current player has a selection or a viewed unit (EEROUserInterface's
/// FrameStarting sets it; the units' scene and the UI's z-buffer clears read it).
pub static RU_UNIT_PANEL_ACTIVE: AtomicBool = AtomicBool::new(false);

/// The render lists as ee_gfx reads them in place (ro_lists.rs' view, valid until the next fill).
pub fn lists_view() -> EeGfxRfilFrame {
    let mut frame = EeGfxRfilFrame::default();
    super::ro_lists::view(&mut frame);
    frame
}

// ---- the units' opacity (ee_gfx fill.rs EeGfxOpacityHost; was EERenderObject.cpp's EEOpacity*)

/// `unit->GetModel()->mModels[index]`.
fn unit_model_part(unit: u64, index: u32) -> Option<ee_sim::geom::model_handle::ModelHandle> {
    let object = crate::gamecpp::gameops_direct::un_get_model(unit as P, &[], &[]) as usize;
    ee_render::gfx::effect_reads::Gobj(object).model(index as usize)
}
fn opacity_model_center(_: *mut c_void, unit: u64, index: u32) -> Ge3DPoint {
    ee_render::gfx::effect_reads::model_center(unit_model_part(unit, index))
}
fn opacity_model_radius(_: *mut c_void, unit: u64, index: u32, frame: u32) -> f32 {
    ee_render::gfx::effect_reads::model_radius(unit_model_part(unit, index), frame as usize)
}
fn opacity_mesh_z(_: *mut c_void, x: f32, y: f32) -> f32 {
    super::rast::world_terrain().mesh_z(x, y)
}

/// EERenderObject::GetUnitOpacity: a unit's opacity this frame (see-through modes, its own fade, buildings fading in
/// front of the near clipping plane); whether it is drawn translucent.
pub(super) fn unit_opacity(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    unit: P,
    stats_scale: f32,
    show_hidden: i32,
    opacity: &mut f32,
) -> bool {
    let host = EeGfxOpacityHost {
        context: std::ptr::null_mut(),
        model_center: opacity_model_center,
        model_radius: opacity_model_radius,
        mesh_z: opacity_mesh_z,
    };
    let viewport = super::rast::game_viewport_ref();
    let cinematic = super::records::g_fields().mInCinematic;
    let orthographic = super::global_objects::with_pref(|p| p.mB5D6);
    let facts = super::records::read_unit_in(owner, super::records::UnitKey::Handle(unit), |world, unit| {
        Some(ee_render::gfx::fill::EeGfxUnitOpacityFacts::of(world, unit, show_hidden, stats_scale))
    })
    .expect("a unit");
    ee_render::gfx::fill::unit_opacity_from_facts(
        &facts,
        || camera.free(),
        cinematic,
        orthographic,
        viewport,
        &host,
        opacity,
    )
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
pub fn ee_gamecpp_ru_draw(camera: &ee_sim::world::camera_targets::CameraTargets, labels: bool) {
    let frame = lists_view();
    // SAFETY: the address of gU4E9330 (a float)
    let grid_phase = super::globals::get!(gU4E9330);
    let scene = EeGfxUnitsScene {
        context: std::ptr::null_mut(),
        viewport: &camera.frame,
        orthographic: super::orthographic(),
        cinematic: super::ro_views::snapshot().in_cinematic,
        collision_spheres: super::records::g_fields().mShowCollisionSpheres,
        interpolate_frames: super::global_objects::with_pref(|p| p.mAnimationSmoothing),
        model_detail: super::global_objects::with_pref(|p| p.mModelDetail),
        free_camera: camera.free(),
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
pub fn ee_gamecpp_ru_frame_done(camera: &ee_sim::world::camera_targets::CameraTargets) {
    if !super::ro_views::snapshot().in_cinematic {
        ee_gamecpp_ru_draw(camera, true);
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
    fn the_lists_view_reads_the_rust_pools() {
        // the pools are Rust's (ro_lists.rs): an unfilled frame has none used, the pools in place
        let f = lists_view();
        assert_eq!((f.units_used, f.shadows_used, f.ghosts.count, f.lines.count, f.picked_ids.count), (0, 0, 0, 0, 0));
        assert!(!f.units.is_null() && !f.shadows.is_null());
    }
}
