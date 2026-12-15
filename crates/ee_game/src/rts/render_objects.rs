//! The render objects the graphics thread draws, as kinds (LLE/UI round 8; were the C++ family under
//! RTSRenderObject: EERenderObject and its six classes EEROEffects, EEROTerrain, EEROGroundShadows, EEROUnits,
//! EEROWater and EEROUserInterface, each overriding the four frame slots).
//!
//! The graphics object's list ([`super::graphics::EeRtsGraphicsFields`]'s `mRenderObjects`) holds kinds; each pass
//! ([`pass`]: FrameStarting 0, SceneStarting 1, RenderScene 2, FrameDone 3) is a match on the kind over the game's
//! bodies (gamecpp ro_views.rs, ro_units.rs, render_object.rs, ro_misc.rs); the slots a class left empty match
//! nothing. Only the terrain's grid mode is owned by a render object. The screens provide
//! their live form data for the UI passes.

use core::sync::atomic::{AtomicI32, Ordering};

use crate::gamecpp::{render_object, ro_misc, ro_units, ro_views};

/// EEROEffects (the original's gU565360): the effects' render queues and the z buffer under them.
pub const EFFECTS: u8 = 0;
/// EEROTerrain (gU56535C): the sky, the terrain, its highlights and grid.
pub const TERRAIN: u8 = 1;
/// EEROGroundShadows (gU565358): the shadows and the effects' ground pass.
pub const GROUND_SHADOWS: u8 = 2;
/// EEROUnits (gU565354): the units' models, rings, bars and labels.
pub const UNITS: u8 = 3;
/// EEROWater (gU565350): the water's animation and draw.
pub const WATER: u8 = 4;
/// EEROUserInterface (gU56534C): frame data and the depth clears under HUD panels.
pub const USER_INTERFACE: u8 = 5;

/// EEROTerrain's `mGridMode` (0 off; non-zero: RenderScene draws the terrain grid).
static GRID_MODE: AtomicI32 = AtomicI32::new(0);
/// The terrain object made (EEROTerrain's ctor): the grid off.
pub fn new_terrain() {
    GRID_MODE.store(0, Ordering::Relaxed);
}

/// EEROTerrain::StepGridMode: the grid mode one step forwards or backwards through 0..17, wrapping around.
pub fn step_grid_mode(backwards: bool) {
    let mode = GRID_MODE.load(Ordering::Relaxed);
    GRID_MODE.store(ee_render::gfx::ffi::ee_gfx_terrain_grid_mode_step(mode, backwards), Ordering::Relaxed);
}

/// The terrain's grid mode (`mGridMode`).
pub fn grid_mode() -> i32 {
    GRID_MODE.load(Ordering::Relaxed) as i32
}

/// The render object `kind`'s pass `which` (0 FrameStarting, 1 SceneStarting, 2 RenderScene, 3 FrameDone).
pub fn pass(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    kind: u8,
    which: u32,
) {
    let ro = core::ptr::null_mut();
    if which == 2 && kind == TERRAIN {
        #[cfg(not(test))]
        {
            ro_views::te_place_sky();
            ro_views::te_place_terrain();
            super::frame::run_pass(ee_render::renderer::Pass::Sky);
        }
    }
    match (kind, which) {
        (EFFECTS, 0) => render_object::ee_gamecpp_ro_queue_effects(session),
        (EFFECTS, 1) => ro_misc::ee_gamecpp_ov_effects_scene_starting(),
        (TERRAIN, 0) => ro_views::ee_gamecpp_te_frame_starting(session),
        (TERRAIN, 2) => ro_views::ee_gamecpp_te_render_scene(ro),
        (GROUND_SHADOWS, 0) => {
            render_object::ee_gamecpp_ro_fn10c036(&session.camera);
            render_object::ee_gamecpp_ro_fill_render_lists(owner, session);
        }
        (GROUND_SHADOWS, 2) => ro_views::ee_gamecpp_gs_render_scene(),
        (UNITS, 0) => render_object::ee_gamecpp_ro_fill_render_lists(owner, session),
        (UNITS, 2) => ro_units::ee_gamecpp_ru_draw(&session.camera, false),
        (UNITS, 3) => ro_units::ee_gamecpp_ru_frame_done(&session.camera),
        (WATER, 0) => {
            // the world map's terrain (the graphics thread's frame), at the clock's time (`TMGetTime`)
            crate::gamecpp::rast::world_render_terrain_mut().update_water_animation(ee_base::time::ee_time_get())
        }
        (WATER, 2) => ro_views::ee_gamecpp_wa_render_scene(),
        (USER_INTERFACE, 0) => ro_views::ee_gamecpp_gu_frame_starting(),
        (USER_INTERFACE, 1) => ro_views::ee_gamecpp_gu_scene_starting(&session.camera),
        _ => {}
    }
}

/// `gGraphics->PostClearRenderObjects()` (message 0x406).
pub fn post_clear() {
    post(0x406, 0);
}

/// `gGraphics->PostPushRenderObject(kind's object)` (message 0x404).
pub fn post_push(kind: u8) {
    post(0x404, kind as usize);
}

/// `gGraphics->PostFadeIn(value)` (message 0x506).
pub fn post_fade_in(value: u32) {
    post(0x506, value as usize);
}

/// A message to the graphics thread of gGraphics (`mThread->Post(message, first, NULL, true)`).
pub fn post(message: u32, first: usize) {
    #[cfg(not(test))]
    {
        let graphics = crate::gamecpp::globals::get!(gGraphics) as usize;
        super::graphics::post_direct(graphics, message, (first, 0));
    }
    #[cfg(test)]
    let _ = (message, first);
}
