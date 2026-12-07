//! The render objects the graphics thread draws, as kinds (LLE/UI round 8; were the C++ family under
//! RTSRenderObject: EERenderObject and its six classes EEROEffects, EEROTerrain, EEROGroundShadows, EEROUnits,
//! EEROWater and EEROUserInterface, each overriding the four frame slots).
//!
//! The graphics object's list ([`super::graphics::EeRtsGraphicsFields`]'s `mRenderObjects`) holds kinds; each pass
//! ([`pass`]: FrameStarting 0, SceneStarting 1, RenderScene 2, FrameDone 3) is a match on the kind over the game's
//! bodies (gamecpp ro_views.rs, ro_units.rs, render_object.rs, ro_misc.rs); the slots a class left empty match
//! nothing. The original's objects were made at start-up (the user interface's with the UI) and only their two
//! members are state: the terrain's grid mode and the user interface's UI manager, both here.

use core::ffi::c_void;
use core::sync::atomic::{AtomicI32, AtomicPtr, Ordering};

use ee_ui::managerobj::EeUiManagerCall;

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
/// EEROUserInterface (gU56534C): the UI's frame data, polygons and text.
pub const USER_INTERFACE: u8 = 5;

/// EEROTerrain's `mGridMode` (0 off; non-zero: RenderScene draws the terrain grid).
static GRID_MODE: AtomicI32 = AtomicI32::new(0);
/// EEROUserInterface's `mUIManager` (its ctor's argument).
static UI_MANAGER: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

/// The terrain object made (EEROTerrain's ctor): the grid off.
pub fn new_terrain() {
    GRID_MODE.store(0, Ordering::Relaxed);
}

/// The user interface's object made for the UI manager `manager` (EEROUserInterface's ctor).
pub fn new_user_interface(manager: *mut c_void) {
    UI_MANAGER.store(manager, Ordering::Relaxed);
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

/// The user interface's UI manager.
pub fn ui_manager() -> *mut c_void {
    UI_MANAGER.load(Ordering::Relaxed)
}

/// One call on the user interface's manager.
fn ui(call: EeUiManagerCall) {
    ee_ui::direct::manager_call(ui_manager().cast(), call, 0, 0, 0);
}

/// Whether the classic path draws the new renderer's `pass` (rts/frame.rs; always under the classic engine).
#[cfg(not(test))]
fn classic(pass: ee_render::renderer::Pass) -> bool {
    super::frame::classic(pass)
}
#[cfg(test)]
fn classic(_: ee_render::renderer::Pass) -> bool {
    true
}

/// The render object `kind`'s pass `which` (0 FrameStarting, 1 SceneStarting, 2 RenderScene, 3 FrameDone). Each
/// RenderScene first asks the new renderer whether the classic path still draws its pass (render.engine).
pub fn pass(kind: u8, which: u32) {
    use ee_render::renderer::Pass;
    let ro = core::ptr::null_mut();
    if which == 2 {
        let classic = match kind {
            // the sky and the terrain are one classic draw until R3 splits them
            TERRAIN => classic(Pass::Sky) | classic(Pass::Terrain),
            GROUND_SHADOWS => classic(Pass::Shadows),
            UNITS => classic(Pass::Models),
            WATER => classic(Pass::Water),
            USER_INTERFACE => classic(Pass::World2d),
            _ => true,
        };
        if !classic {
            return;
        }
    }
    match (kind, which) {
        (EFFECTS, 0) => render_object::ee_gamecpp_ro_queue_effects(ro),
        (EFFECTS, 1) => ro_misc::ee_gamecpp_ov_effects_scene_starting(),
        (TERRAIN, 0) => ro_views::ee_gamecpp_te_frame_starting(ro),
        (TERRAIN, 2) => ro_views::ee_gamecpp_te_render_scene(ro),
        (GROUND_SHADOWS, 0) => {
            render_object::ee_gamecpp_ro_fn10c036(ro);
            render_object::ee_gamecpp_ro_fill_render_lists(ro);
        }
        (GROUND_SHADOWS, 2) => ro_views::ee_gamecpp_gs_render_scene(),
        (UNITS, 0) => render_object::ee_gamecpp_ro_fill_render_lists(ro),
        (UNITS, 2) => ro_units::ee_gamecpp_ru_draw(false),
        (UNITS, 3) => ro_units::ee_gamecpp_ru_frame_done(),
        (WATER, 0) => {
            // SAFETY: the world map's live mesh (the graphics thread's frame)
            unsafe {
                ee_render::ge::tmobj::EeGeTerrainMesh::update_water_animation(
                    crate::gamecpp::rast::world_mesh() as *mut _
                )
            }
        }
        (WATER, 2) => ro_views::ee_gamecpp_wa_render_scene(),
        (USER_INTERFACE, 0) => ro_views::ee_gamecpp_gu_frame_starting(ro),
        (USER_INTERFACE, 1) => ro_views::ee_gamecpp_gu_scene_starting(),
        (USER_INTERFACE, 2) => ro_views::ee_gamecpp_gu_render_scene(ro),
        (USER_INTERFACE, 3) => ui(EeUiManagerCall::DrawText),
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
