//! The render objects' per-frame bodies (was EERenderObject.cpp; game core lane round 9): the frame's render lists
//! (FillRenderLists: the visible tiles' units, map objects and remembered ones, the ghost units, the music and the
//! ambient sounds), the scene's clocks, fade, letterbox, camera and time-of-day lights (Fn10C036), the terrain pass's
//! set-up (Fn10E8D1), the effects' rows, the lighting set-ups' rasterizer calls, the scene's start and release, the
//! render objects' posts, and the raster table's and the fill host's answers that were more than one C++ statement.
//! Each C++ call or member is a case of EERenderObject.cpp's `EECore9OpA` ([`super::EeGameCpp`]); the C++ functions
//! forward here. The arithmetic is ee_gfx's (scene.rs, capture.rs, fill.rs, lighting.rs), called as the C++ called it.
//!
//! Only a game with a window runs these (the tour, gates.sh): EE-SIM draws nothing.

use std::collections::BTreeSet;
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeTransformation, GeVector};
use ee_base::math::um;
use ee_render::gfx::capture;
use ee_render::gfx::effect_reads::Gobj;
use ee_render::gfx::effects::EeGfxColor;
use ee_render::gfx::fill::{
    fill_object_fields, fill_unit_fields, EeGfxFillFrame, EeGfxFillMorale, EeGfxFillObject, EeGfxFillPoint,
    EeGfxFillUnit, FillHost,
};
use ee_render::gfx::lighting::{lighting, EeGfxLighting, EeGfxLightingInputs, EeGfxRasterOpKind};
use ee_render::gfx::raster::EeGfxTextureLoad;
use ee_render::gfx::rfil::{EeGfxListGhost, EeGfxListLine, EeGfxListUnit};
use ee_render::gfx::scene::{self, EeGfxSceneClocks, EeGfxSceneFade};
use ee_render::gfx::walk::EeGfxDrawnHost;

use ee_render::geval::values::ee_ge_viewport_copy;
use ee_render::geval::viewport_ffi::{
    ee_ge_viewport_set_camera, ee_ge_viewport_set_depth_range, ee_ge_viewport_set_rear,
};

use super::music_io::EeGamecppMusicMembers;
use super::rast::{
    game_viewport, rast, rear_clipping, tex_mip_bias, tex_reference, tex_stage, view_rectangle, world_render_terrain,
    world_render_terrain_mut, world_terrain, TexStage,
};
use super::records::dop;
use super::ro_lists::{object_at, object_count, set_object_count, set_unit_count, unit_at, unit_count, with_pools};
use super::{set_position, P};

/// `gMouse->mPosition`.
#[cfg(not(test))]
fn pointer_position() -> Ge2DPoint {
    let mut at = Ge2DPoint::default();
    crate::rts::ge_direct::mouse_position(super::globals::get!(gMouse) as usize, &mut at);
    at
}

#[cfg(test)]
fn pointer_position() -> Ge2DPoint {
    unreachable!("no mouse in the tests")
}

/// A player's colour (`mColor`).
fn player_color(player: P) -> [f32; 3] {
    super::pcolor(player)
}

/// The class's scaffolding model for player `player` (`gWorld.mPlayers[player]`'s upgrade of the scaffolding class),
/// 0 for a class without one.
fn scaffolding_model(class: P, player: usize) -> P {
    let Some(scaffolding) = super::records::uc_links(class).mScaffoldingClass else {
        return 0;
    };
    let upgrade = super::records::player_upgrade(super::records::g_player(player), u32::from(scaffolding.raw()));
    super::records::stats_links(upgrade).mModel.raw()
}

/// A render unit of the pool by its head (the fill's `out`).
fn list_unit<'a>(out: *mut EeGfxFillUnit) -> &'a mut EeGfxListUnit {
    // SAFETY: `out` points to the `head` field of a pooled `EeGfxListUnit`.
    super::records::at_head_mut((out as usize).wrapping_sub(core::mem::offset_of!(EeGfxListUnit, head)), 0)
}

/// A render unit of the pool by its address (`unit_at`).
fn list_unit_at<'a>(out: P) -> &'a mut EeGfxListUnit {
    // SAFETY: `out` is a live pooled `EeGfxListUnit`.
    super::records::at_head_mut(out, 0)
}

/// A render object of the pool by its address (`object_at`).
fn fill_object_at<'a>(out: P) -> &'a mut EeGfxFillObject {
    // SAFETY: `out` is a live pooled `EeGfxFillObject`.
    super::records::at_head_mut(out, 0)
}

/// `gMusicFollowsBattle` (a reference into the preferences).
fn music_follows_battle() -> bool {
    *super::records::at_head_mut::<bool>(super::global_objects::gMusicFollowsBattle.0 as P, 0)
}

fn scene_fade<'a>() -> &'a mut EeGfxSceneFade {
    // SAFETY: the fade state singleton
    super::gfxops_direct::scene_fade_mut()
}

/// `kUnitTypeRoboticFarm`, `kUnitTypeSpaceTurret`, `kUnitTypeOrbitalSpaceStation` (static_asserted by the C++).
const RO_TYPE_ROBOTIC_FARM: u32 = 0x33a;
const RO_TYPE_SPACE_TURRET: i64 = 0x302;
const RO_TYPE_ORBITAL_STATION: i64 = 0x31f;
/// `kAreaEffectMorale`, `kAreaEffectMoraleFromBuildings`, `kAreaEffectMoraleFromMilitaryHeroes`.
#[cfg_attr(test, allow(dead_code))]
const RO_AE_MORALE: [i64; 3] = [2, 5, 6];
/// `kStageOpModulate`.
const RO_STAGE_MODULATE: i64 = 2;
/// The render pools' sizes (`EERenderLists::mRenderUnits`, `mRenderShadows`).
const RO_UNIT_POOL: u32 = 0x200;
const RO_OBJECT_POOL: u32 = 0x600;
/// FillRenderLists' yaw offset (pi / 4) and the music check's period (ms).
const RO_YAW_OFFSET: f32 = 0.78539819;
const RO_MUSIC_PERIOD: u32 = 0xfa;
/// DrawGroundCircle's points (the 50 and the first again).
const RO_RING_POINTS: usize = 0x33;

/// the space-cliff and cliff-edge textures (`sCliffTextures`, 0x4be37c)
const RO_CLIFF_TEXTURES: [&CStr; 13] = [
    c"textures\\spacecliff_1",
    c"textures\\spacecliff_2",
    c"textures\\spacecliff_3",
    c"textures\\spacecliff_4",
    c"textures\\spacecliff_5",
    c"textures\\spacecliff_6",
    c"textures\\spacecliff_7",
    c"textures\\spacecliff_8",
    c"textures\\cliffedge_1",
    c"textures\\cliffedge_2",
    c"textures\\cliffedge_3",
    c"textures\\cliffedge_4",
    c"textures\\cliffedge_5",
];

// the file's statics that only these bodies read (the original's .bss; provisional names)
/// `sSwayClock` (0x529084) and its last time `sU529094`
static SWAY_CLOCK: AtomicU32 = AtomicU32::new(0);
static SWAY_LAST: AtomicU32 = AtomicU32::new(0);
/// `sU529090`: the music check's last time; `sL52908C`: the frame counter
static MUSIC_LAST: Mutex<u32> = Mutex::new(0);
static FRAME_COUNTER: Mutex<u32> = Mutex::new(0);
/// Fn10C036's and Fn10E8D1's `static unsigned long sLastTime = TMGetTime()`
static SCENE_LAST: Mutex<Option<u32>> = Mutex::new(None);
static TERRAIN_LAST: Mutex<Option<u32>> = Mutex::new(None);
/// The space-cliff textures (was gU4E8EF0, 0x4e8ef0; loaded once by LoadCliffTextures, referenced, handed to the
/// terrain mesh; dereferenced at the graphics shutdown).
pub(crate) static CLIFF_TEXTURES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// `sSceneInitialised` (0x529064) and the scene's bitmap `sU529060`
static SCENE_INITIALISED: AtomicBool = AtomicBool::new(false);
static SCENE_BITMAP: AtomicUsize = AtomicUsize::new(0);

/// `gRenderEnvironment` (ee/EERenderLists.h `EERenderEnvironment`), member for member.
struct RenderEnv {
    direction: [f32; 3],
    terrain_ambient_color: [f32; 3],
    terrain_light_color: [f32; 3],
    unit_ambient_color: [f32; 3],
    unit_light_color: [f32; 3],
    prelit_color: [f32; 3],
    dim_prelit_color: [f32; 3],
    color54: [f32; 3],
    unit_ambient_intensity: f32,
    unit_light_intensity: f32,
    terrain_ambient_intensity: f32,
    terrain_light_intensity: f32,
    sea_level: f32,
    time_of_day: f32,
    water_phase: f32,
    cloud_offset: f32,
    wind_speed: f32,
    camera_yaw: f32,
    show_hidden_units: i32,
    b8c: bool,
    time_of_day_changed: bool,
}

/// `EERenderFrameInfo` (ee/EERenderLists.h), member for member: FillRenderLists' frame state.
struct FrameInfo {
    picked_unit: P,
    yaw: f32,
    fighting: f32,
    frame: u32,
    ambient: bool,
}

/// `GETextureDescription` (lle/GETextureManager.h), member for member.
#[repr(C)]
struct TextureDescription {
    surface_volatility: u32,
    frame_format: u32,
    pixel_depth: u32,
    mip_levels_to_drop: i32,
    is_3d_renderable: bool,
    transparency: bool,
    has_alpha: bool,
    mip_maps: bool,
    use_texture_pack: bool,
}

fn now() -> u32 {
    ee_base::time::ee_time_get() as u32
}

fn world() -> P {
    crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize
}

/// `gRenderEnvironment` (0x528ce0; its ctor 0x111722): the graphics thread's lighting and sky state, Rust's since
/// round 10 (no C++ reads it).
const RO_WHITE: [f32; 3] = [1.0, 1.0, 1.0];
static RENDER_ENV: Mutex<RenderEnv> = Mutex::new(RenderEnv {
    direction: [0.0; 3],
    terrain_ambient_color: RO_WHITE,
    terrain_light_color: RO_WHITE,
    unit_ambient_color: RO_WHITE,
    unit_light_color: RO_WHITE,
    prelit_color: RO_WHITE,
    dim_prelit_color: RO_WHITE,
    color54: RO_WHITE,
    unit_ambient_intensity: 0.0,
    unit_light_intensity: 0.0,
    terrain_ambient_intensity: 0.0,
    terrain_light_intensity: 0.0,
    sea_level: 0.0,
    time_of_day: 0.0,
    water_phase: 0.0,
    cloud_offset: 0.0,
    wind_speed: 1.25e-6,
    camera_yaw: 0.0,
    show_hidden_units: 1,
    b8c: false,
    time_of_day_changed: true,
});

fn with_env<R>(f: impl FnOnce(&mut RenderEnv) -> R) -> R {
    f(&mut RENDER_ENV.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `gRenderEnvironment.mCameraYaw` (the units' scene).
pub fn camera_yaw() -> f32 {
    with_env(|e| e.camera_yaw)
}

/// `gRenderEnvironment.mTimeOfDay` and `mCloudOffset` (the terrain's frame).
pub fn time_of_day_and_cloud_offset() -> (f32, f32) {
    with_env(|e| (e.time_of_day, e.cloud_offset))
}

/// `gRenderEnvironment.mCloudOffset = offset` (the terrain's frame).
pub fn set_cloud_offset(offset: f32) {
    with_env(|e| e.cloud_offset = offset);
}

/// A C++ bool global by its address op.
/// `gOrthographicView`.
pub(crate) fn orthographic() -> bool {
    super::orthographic()
}

/// `gUnitPicker`.
fn picker() -> *mut c_void {
    super::picker::unit_picker() as *mut c_void
}

/// `gUnitPicker.AddUnit(unit, transformation, pixel size)`.
fn picker_add(unit: P, t: &GeTransformation, size: f32) {
    super::picker::ee_gamecpp_picker_add_unit(picker(), unit as *mut c_void, t, size);
}

fn color(c: [f32; 3]) -> EeGfxColor {
    EeGfxColor { red: c[0], green: c[1], blue: c[2] }
}

fn rgb(c: EeGfxColor) -> [f32; 3] {
    [c.red, c.green, c.blue]
}

/// `GETransformation::SetElement(3, 0..3, 0 0 0 1)`.
fn set_bottom_row(t: &mut GeTransformation) {
    t.m[3] = [0.0, 0.0, 0.0, 1.0];
}

/// A transformation facing the yaw at a point (the map objects' and IsUnitDrawn's model placement).
fn placed(yaw: f32, x: f32, y: f32, z: f32) -> GeTransformation {
    let mut t = GeTransformation::default();
    t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
    set_position(&mut t, x, y, z);
    set_bottom_row(&mut t);
    t
}

/// The camera's yaw: the world's forward (0, 1, 0) through the camera transformation.
fn camera_direction() -> GeVector {
    let t = super::records::g_rts().mTransformation;
    t.apply_vector(GeVector::new(0.0, 1.0, 0.0))
}

enum RoCmd<'a> {
    PmVisible(*const c_void, *mut ee_render::geval::viewport::GeViewport, bool),
    EffectQueuesClear(bool),
    EffectQueuesFill(*const i64, usize),
    StartupGameView(&'a GeRectangle),
    FillUnitDrawn(u64, u64, u64, bool, u32, u32, *mut ee_render::gfx::walk::EeGfxDrawnHost),
    PickIds(P, *const c_void, bool, *mut c_void, &'a mut Vec<u32>),
    PickerPick(*mut c_void, *const f32),
    CaptureGroundCircle(
        &'a ee_render::gfx::ffi_effect::EeGfxParticleGround,
        f32,
        f32,
        f32,
        *mut Ge3DPoint,
        &'a mut f32,
    ),
    FillUnitFields(
        &'a ee_sim::World,
        ee_sim::world::UnitView<'a>,
        *mut ee_render::gfx::fill::EeGfxFillUnit,
        &'a ee_render::gfx::fill::EeGfxFillFrame,
        &'a mut ee_render::gfx::fill::EeGfxFillUnitResult,
    ),
}

fn exec_ro(cmd: RoCmd<'_>) -> usize {
    // SAFETY: live graphics-thread render objects, terrain mesh, effect queues, and picker
    unsafe {
        match cmd {
            RoCmd::PmVisible(placed, vp, ortho) => ee_render::ge::modobj::ee_ge_pm_visible(placed, vp, ortho) as usize,
            RoCmd::EffectQueuesClear(all) => {
                ee_render::gfx::effect_obj::ee_gfx_effect_queues_clear(all);
                0
            }
            RoCmd::EffectQueuesFill(p, count) => {
                ee_render::gfx::effect_obj::ee_gfx_effect_queues_fill(p, count);
                0
            }
            RoCmd::StartupGameView(view) => {
                super::startup::ee_gamecpp_startup_game_view(view);
                0
            }
            RoCmd::FillUnitDrawn(unit, tile, player, free_camera, units, objects, host) => {
                ee_render::gfx::fill::ee_gfx_fill_unit_drawn(unit, tile, player, free_camera, units, objects, host)
                    as usize
            }
            RoCmd::PickIds(pk, rect, all, player, out) => {
                *out = super::picker::pick_ids(pk, rect, all, player, 0);
                0
            }
            RoCmd::PickerPick(pk, at) => super::picker::ee_gamecpp_picker_pick(pk, at, 1, false) as usize,
            RoCmd::CaptureGroundCircle(ground, x, y, r, pts, out_w) => {
                *out_w = ee_render::gfx::ffi_scene::ee_gfx_capture_ground_circle(ground, x, y, r, pts);
                0
            }
            RoCmd::FillUnitFields(world, view, head, frame, out) => {
                *out = fill_unit_fields(world, view, head, frame, &mut GameFill(world));
                0
            }
        }
    }
}

fn placed_visible(placed: &ee_render::ge::modobj::PlacedModel) -> bool {
    exec_ro(RoCmd::PmVisible(core::ptr::from_ref(placed).cast(), super::rast::game_viewport(), orthographic())) != 0
}

/// `GEPhysicalModel(model, location, scale).Intersects(gViewport, gOrthographicView)`.
fn model_in_view(model: P, t: &GeTransformation, scale: f32) -> bool {
    let placed = ee_render::ge::modobj::PlacedModel { location: *t, model: model as *mut c_void, scale, frame: 0 };
    placed_visible(&placed)
}

// ---------------------------------------------------------------------------------------------- the scene

/// EEInitialiseScene: the light and the time-of-day colour, the fade and letterbox, the scene's flags, the effect
/// queues, the render units' bars, once per scene, and the shared bitmap.
pub fn ee_gamecpp_ro_initialise_scene() {
    if SCENE_INITIALISED.load(Relaxed) {
        return;
    }
    super::gfxops_direct::light_set_attenuation(0, 1.0);
    super::gfxops_direct::light_set_attenuation(1, 0.0);
    with_env(|e| e.time_of_day = -100.0);
    super::gfxops_direct::light_set_style(1);
    super::gfxops_direct::light_set_attenuation(2, 0.0);
    let amb = super::gfxops_direct::ambient_color_mut();
    (amb.red, amb.green, amb.blue) = (0.663, 0.784, 1.0);
    scene::reset(super::gfxops_direct::scene_fade_mut());
    effect_queues_clear(false);
    super::globals::set!(gB529066, false);
    super::globals::set!(gCameraFollowing, false);
    super::globals::set!(gB529068, false);
    super::globals::set!(gF4BE374, 1.0);
    with_pools(|p| {
        for u in p.units.iter_mut() {
            u.health_bars.resize(1, 0.0);
        }
    });
    SCENE_INITIALISED.store(true, Relaxed);
    SCENE_BITMAP.store(super::new_bitmap(), Relaxed);
}

fn effect_queues_clear(all: bool) {
    exec_ro(RoCmd::EffectQueuesClear(all));
}

/// EEReleaseScene: the effect queues' references dropped, the render pools and lists emptied, the shared bitmap
/// released and the unit picker reset (only after EEInitialiseScene).
pub fn ee_gamecpp_ro_release_scene() {
    if !SCENE_INITIALISED.load(Relaxed) {
        return;
    }
    super::world_read_lock(true);
    effect_queues_clear(true);
    super::world_read_lock(false);
    unload_render_objects();
    unload_render_units();
    clear_lists();
    set_unit_count(0);
    set_object_count(0);
    unload_ghost_records();
    super::release_counted(SCENE_BITMAP.load(Relaxed));
    crate::gamecpp::sim_calls::picker_reset();
    SCENE_INITIALISED.store(false, Relaxed);
}

/// The six texture maps and the two selected lists emptied (FillRenderLists' and EEReleaseScene's order).
fn clear_lists() {
    super::ro_lists::clear();
}

/// UnloadRenderShadows: every pooled map object's media unloaded, the pool emptied.
fn unload_render_objects() {
    let count = object_count();
    for i in 0..count {
        let object = with_pools(|p| p.objects[i as usize].object as P);
        super::media_load(object, false);
    }
    set_object_count(0);
}

/// UnloadRenderUnits: every pooled render unit's media unloaded, its bars and turning parts reset; the pointed-at
/// unit and object cleared, the pool emptied.
fn unload_render_units() {
    let count = unit_count();
    for i in 0..count {
        let head = with_pools(|p| p.units[i as usize].head);
        super::media_load(head.source as P, false);
        if head.source2 != 0 {
            super::media_load(head.source2 as P, false);
        }
        with_pools(|p| {
            let u = &mut p.units[i as usize];
            u.health_bars.resize(1, 0.0);
            u.turret_angles.clear();
            u.turret_models.clear();
            u.orbital_angles.clear();
            u.orbital_models.clear();
            u.wheel_angles.clear();
            u.wheel_models.clear();
        });
    }
    super::ro_lists::clear_selected();
    set_unit_count(0);
}

/// UnloadGhostRecords: the ghost records emptied from the back, each one's media unloaded.
fn unload_ghost_records() {
    while let Some(g) = with_pools(|p| p.ghosts.pop()) {
        super::media_load(g.unit.head.source as P, false);
    }
}

/// EEStartLetterboxOut / EEStartLetterboxIn over a number of frames (at once for 0).
pub fn ee_gamecpp_ro_letterbox(out: bool, frames: u32) {
    let zoom = super::globals::get!(gF4BE374);
    scene::start_letterbox(scene_fade(), out, frames as u32, zoom)
}

/// TEST ONLY (the renderer's reference scenes, fixture/scene.rs): the frame clocks restarted at time `now` (the
/// graphics thread's frozen clock): the grid, water, ripple, cloud and sway clocks at 0 and the last frame times at `now`,
/// so the frames show the same phases whatever the run's history.
pub fn restart_frame_clocks(now: u32) {
    *SCENE_LAST.lock().unwrap() = Some(now);
    *TERRAIN_LAST.lock().unwrap() = Some(now);
    with_env(|e| {
        e.water_phase = 0.0;
        e.cloud_offset = 0.0;
    });
    super::globals::set!(gU4E9330, 0.0);
    ee_render::renderer::terrain_state::TerrainRender::restart_water_animation();
    ee_render::dx7::rastobj::EeDx7Rasterizer::restart_water_time();
    // the trees' sway: its clock at 0, its last step now (it steps every period of the frozen clock: never)
    SWAY_CLOCK.store(0, Relaxed);
    SWAY_LAST.store(now, Relaxed);
}

/// EERenderObject::Fn10C036: the grid, water and cloud clocks, the light fade, the letterbox and the view zoom (the
/// bars cleared, the view band set, the UI's backgrounds shown or hidden), the camera and viewport, and the light
/// colours on a time-of-day change; once per frame (gB529066).
pub fn ee_gamecpp_ro_fn10c036(_ro: *mut c_void) {
    let time_of_day = crate::gamecpp::records::world(world()).mTimeOfDay;
    let last = {
        let mut s = SCENE_LAST.lock().unwrap();
        *s.get_or_insert_with(now)
    };
    if super::globals::get!(gB529066) {
        return;
    }
    let now = now();
    let elapsed = now.wrapping_sub(last) as f32;
    *SCENE_LAST.lock().unwrap() = Some(now);
    // the clocks, the fade and the letterbox: ee_gfx scene.rs
    let wind = super::weather::ef(super::records::g_fields().mEnvironmentManager as P).mWind;
    let grid = super::globals::get!(gU4E9330);
    let zoom = super::globals::get!(gF4BE374);
    let grid_next = with_env(|e| {
        e.wind_speed = wind;
        let mut clocks =
            EeGfxSceneClocks { grid_phase: grid, water_phase: e.water_phase, cloud_offset: e.cloud_offset };
        scene::step_clocks(&mut clocks, elapsed, e.wind_speed);
        e.water_phase = clocks.water_phase;
        e.cloud_offset = clocks.cloud_offset;
        clocks.grid_phase
    });
    let step = scene::step(super::gfxops_direct::scene_fade_mut(), elapsed, zoom);
    super::globals::set!(gU4E9330, grid_next);
    let height = (super::records::settings().mGameWindowHeight as i64) as i32 as f32;
    let width = (super::records::settings().mGameWindowWidth as i64) as i32 as f32;
    let bars = scene::letterbox(step.zoom, height);
    let clear = |top: f32, bottom: f32| {
        let r = GeRectangle { bottom, left: 0.0, right: width, top };
        rast().clear_black(&r);
    };
    if step.clear_bars {
        clear(0.0, bars.top_bar_end);
        clear(bars.bottom_bar_start, height);
    }
    // the zoom changed: the view band, the bars cleared (one row more at the top), the UI's backgrounds at full view
    if step.set_view {
        let view = GeRectangle { bottom: bars.bottom, left: bars.left, right: bars.right, top: bars.top };
        exec_ro(RoCmd::StartupGameView(&view));
        clear(0.0, bars.top_bar_end + 1.0);
        clear(bars.bottom_bar_start, height);
        if step.show_backgrounds {
            super::gfxops_direct::show_all_backgrounds(true);
            super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
        }
        if step.hide_backgrounds {
            super::gfxops_direct::show_all_backgrounds(false);
            super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
        }
    }
    super::globals::set!(gF4BE374, step.zoom);
    let (game, r) = (game_viewport(), rast());
    ee_ge_viewport_set_camera(super::records::ref_mut(game), &super::records::g_rts().mTransformation);
    r.set_viewport(game);
    ee_ge_viewport_copy(super::rast::frame_viewport_mut(), super::records::ref_of(game));
    let direction = camera_direction();
    let wind = super::records::g_fields().mWindDirection;
    let wind_direction = [wind.x, wind.y, wind.z];
    let changed = with_env(|e| {
        e.camera_yaw = um::um_arctan2(-direction.x, direction.y);
        e.direction = wind_direction;
        e.sea_level = 0.0;
        e.b8c = false;
        e.time_of_day != time_of_day
    });
    if changed {
        let amb = *super::gfxops_direct::ambient_color_mut();
        let (ambient, sun, moon) = (
            [amb.red, amb.green, amb.blue],
            super::records::world(world()).mSunDirection,
            super::records::world(world()).mMoonDirection,
        );
        // the blend of the 17 key frames, the lit direction and the prelit colour: ee_gfx scene.rs
        let mut tables = scene::initial_tables();
        tables.ambient_color = color(ambient);
        tables.sun = sun;
        tables.moon = moon;
        let light = scene::daylight(&tables, time_of_day);
        *super::gfxops_direct::sun_direction_mut() = light.direction;
        with_env(|e| {
            e.time_of_day = time_of_day;
            e.time_of_day_changed = true;
            let blend = rgb(light.light);
            let prelit = rgb(light.prelit);
            e.terrain_light_color = blend;
            e.unit_light_color = blend;
            e.terrain_ambient_color = ambient;
            e.unit_ambient_color = ambient;
            e.terrain_light_intensity = light.light_intensity;
            e.unit_light_intensity = light.light_intensity;
            e.terrain_ambient_intensity = light.ambient_intensity;
            e.unit_ambient_intensity = light.unit_ambient_intensity;
            e.prelit_color = prelit;
            e.dim_prelit_color = rgb(light.dim_prelit);
            e.color54 = prelit;
        });
    } else {
        with_env(|e| e.time_of_day_changed = false);
    }
    if (changed || step.fade_changed) && super::globals::get!(gCameraFollowing) {
        apply_lighting(EeGfxLighting::Terrain);
        let lights = rast().light_terrain(world_render_terrain());
        super::ro_views::te_terrain_lights(lights);
    }
    let hidden = *super::records::at_head_mut::<i32>(super::global_objects::gHiddenUnitsMode.0 as P, 0);
    with_env(|e| e.show_hidden_units = hidden);
    super::globals::set!(gB529066, true);
}

/// EERenderObject::Fn10E8D1: the terrain pass's set-up: the frame's scene state, the space-cliff textures, the
/// visible terrain and its lighting, then the camera transform (at most every 100 ms while the camera follows).
pub fn ee_gamecpp_ro_fn10e8d1(ro: *mut c_void) {
    let last = {
        let mut s = TERRAIN_LAST.lock().unwrap();
        *s.get_or_insert_with(now)
    };
    let viewport = rast().viewport();
    let now = now();
    let elapsed = now.wrapping_sub(last);
    if !super::globals::get!(gCameraFollowing) {
        ee_gamecpp_ro_fn10c036(ro);
        if crate::gamecpp::gameops_direct::mesh_is_space_map(0, &[], &[]) != 0
            && world_render_terrain().space_cliff_texture_count() < 1
            && CLIFF_TEXTURES.lock().unwrap().is_empty()
        {
            load_cliff_textures();
        }
        let need_cliffs = crate::gamecpp::gameops_direct::mesh_is_space_map(0, &[], &[]) != 0
            && world_render_terrain().space_cliff_texture_count() < 1;
        let render = world_render_terrain_mut();
        if need_cliffs {
            // SAFETY: the loaded space-cliff textures, live GE textures held for the game (`CLIFF_TEXTURES`)
            unsafe { render.set_space_cliff_textures(&CLIFF_TEXTURES.lock().unwrap()) };
        }
        render.update_visible_terrain(world_terrain(), super::records::ref_of(viewport), orthographic());
        apply_lighting(EeGfxLighting::Terrain);
        let lights = rast().light_terrain(world_render_terrain());
        super::ro_views::te_terrain_lights(lights);
    }
    if !super::globals::get!(gCameraFollowing) || elapsed >= 100 {
        let following = super::globals::get!(gCameraFollowing);
        let ripple = rast().transform_to_camera(world_render_terrain(), elapsed as f32 / 1000.0, following);
        super::ro_views::te_terrain_ripple(ripple);
        *TERRAIN_LAST.lock().unwrap() = Some(now);
    }
    super::globals::set!(gCameraFollowing, true);
}

/// LoadCliffTextures: the space-cliff and cliff-edge textures loaded into gU4E8EF0 (modulated, referenced).
fn load_cliff_textures() {
    let description = TextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth: 16,
        mip_levels_to_drop: 0,
        is_3d_renderable: false,
        transparency: false,
        has_alpha: true,
        mip_maps: true,
        use_texture_pack: true,
    };
    for name in RO_CLIFF_TEXTURES {
        let texture =
            super::gfxops_direct::load_texture(name.as_ptr().cast(), core::ptr::from_ref(&description).cast());
        tex_stage(texture, TexStage::AlphaMode, RO_STAGE_MODULATE);
        tex_stage(texture, TexStage::ColorMode, RO_STAGE_MODULATE);
        tex_reference(texture);
        CLIFF_TEXTURES.lock().unwrap().push(texture);
    }
}

/// The raster table's load_texture (ee_gfx raster.rs): a texture loaded with its stage settings.
///
/// # Safety
/// `name` is a NUL-terminated path, `load` a readable `EeGfxTextureLoad`.
pub fn ee_gamecpp_ro_load_texture(name: *const u8, l: &EeGfxTextureLoad) -> *mut c_void {
    let description = TextureDescription {
        surface_volatility: l.volatility as u32,
        frame_format: l.frame_format as u32,
        pixel_depth: l.pixel_depth as u32,
        mip_levels_to_drop: l.mip_levels_to_drop as i32,
        is_3d_renderable: false,
        transparency: false,
        has_alpha: l.has_alpha,
        mip_maps: l.mip_maps,
        use_texture_pack: true,
    };
    let texture = super::gfxops_direct::load_texture(name.cast(), core::ptr::from_ref(&description).cast());
    if l.reference {
        tex_reference(texture);
    }
    tex_stage(texture, TexStage::AlphaMode, l.alpha_mode as i64);
    tex_stage(texture, TexStage::ColorMode, l.color_mode as i64);
    tex_stage(texture, TexStage::MinFilterMode, l.min_filter as i64);
    tex_stage(texture, TexStage::MagFilterMode, l.mag_filter as i64);
    tex_stage(texture, TexStage::MipFilterMode, l.mip_filter as i64);
    tex_mip_bias(texture, l.mip_bias);
    tex_stage(texture, TexStage::TextureAddressingMode, l.addressing as i64);
    texture as *mut c_void
}

/// EERenderObject::QueueEffects: the effect render queues rebuilt over the visible tile rows (ee_gfx effect_obj.rs).
pub fn ee_gamecpp_ro_queue_effects(_ro: *mut c_void) {
    let visible = world_render_terrain().visible_rows();
    let count = visible.len();
    let rows: Vec<i64> = visible.iter().flat_map(|row| row.map(i64::from)).collect();
    let p = if rows.is_empty() { std::ptr::null() } else { rows.as_ptr() };
    // SAFETY: `count` rows of three
    exec_ro(RoCmd::EffectQueuesFill(p, count));
}

// ---------------------------------------------------------------------------------------------- the lighting

/// The lighting set-ups (SetSceneFog, SetLightingOff, SetTerrainLighting, the raster table's): ee_gfx lighting.rs's
/// rasterizer calls over the environment, applied in order.
pub fn ee_gamecpp_ro_lighting(kind: u32) {
    let kind = match kind {
        0 => EeGfxLighting::SceneFog,
        1 => EeGfxLighting::FogOff,
        2 => EeGfxLighting::Off,
        3 => EeGfxLighting::Prelit,
        4 => EeGfxLighting::Cloud,
        5 => EeGfxLighting::White,
        6 => EeGfxLighting::Terrain,
        7 => EeGfxLighting::MapObject,
        8 => EeGfxLighting::Unit,
        9 => EeGfxLighting::RestoreUnit,
        _ => EeGfxLighting::DimUnit,
    };
    apply_lighting(kind);
}

/// The lighting's reads: the fog colour (gU4E9220), the sun's direction (gU4E9210) and the fade's light level.
fn light_reads() -> ([f32; 3], GeVector, f32) {
    let fog = *super::gfxops_direct::fog_color_mut();
    (
        [fog.red, fog.green, fog.blue],
        *super::gfxops_direct::sun_direction_mut(),
        super::gfxops_direct::scene_fade_mut().light_fade,
    )
}

/// The sky's lights for the wgpu sky pass: the light fade and the clouds' colour.
#[cfg(not(test))]
pub(crate) fn sky_lights() -> (f32, EeGfxColor) {
    let fade = light_reads().2;
    (fade, with_env(|e| color(e.color54)))
}

/// The scene's fog (`SceneFog`'s ops): (start, end, colour), None when it is off (the orthographic view).
#[cfg(not(test))]
pub(crate) fn scene_fog() -> Option<(f32, f32, [f32; 3])> {
    let ops = lighting(EeGfxLighting::SceneFog, &lighting_inputs());
    let (mut on, mut range, mut color) = (false, (0.0, 0.0), [0.0; 3]);
    for op in ops.as_slice() {
        match op.kind {
            EeGfxRasterOpKind::Fog => on = op.value != 0,
            EeGfxRasterOpKind::FogRange => range = (op.f[0], op.f[1]),
            EeGfxRasterOpKind::FogColor => color = op.f,
            _ => {}
        }
    }
    on.then_some((range.0, range.1, color))
}

/// The lighting's inputs as the frame has them.
fn lighting_inputs() -> EeGfxLightingInputs {
    let (fog, sun, fade) = light_reads();
    with_env(|e| EeGfxLightingInputs {
        light_fade: fade,
        fog_color: color(fog),
        orthographic: super::orthographic(),
        unit_lighting: *super::records::at_head_mut::<bool>(super::global_objects::gUnitLighting.0 as P, 0),
        rear_clipping: rear_clipping(game_viewport()),
        zoom_lock: *super::records::at_head_mut::<f32>(super::global_objects::gZoomLock.0 as P, 0),
        prelit: color(e.prelit_color),
        dim_prelit: color(e.dim_prelit_color),
        cloud: color(e.color54),
        terrain_ambient: color(e.terrain_ambient_color),
        terrain_light: color(e.terrain_light_color),
        unit_ambient: color(e.unit_ambient_color),
        unit_light: color(e.unit_light_color),
        terrain_ambient_intensity: e.terrain_ambient_intensity,
        terrain_light_intensity: e.terrain_light_intensity,
        unit_ambient_intensity: e.unit_ambient_intensity,
        unit_light_intensity: e.unit_light_intensity,
        sun,
    })
}

fn apply_lighting(kind: EeGfxLighting) {
    let ops = lighting(kind, &lighting_inputs());
    let r = rast();
    for op in ops.as_slice() {
        let (v, f) = (op.value, &op.f[..]);
        match op.kind {
            EeGfxRasterOpKind::Fog => r.set_fog(v),
            EeGfxRasterOpKind::FogColor => r.set_fog_color(f),
            EeGfxRasterOpKind::FogRange => r.set_fog_range(f[0], f[1]),
            EeGfxRasterOpKind::FogType => r.set_fog_type(v),
            EeGfxRasterOpKind::AmbientColor => r.set_ambient_color(f),
            EeGfxRasterOpKind::AmbientIntensity => r.set_ambient_intensity(f[0]),
            EeGfxRasterOpKind::RemoveLights => r.remove_all_lights(),
            EeGfxRasterOpKind::Lighting => r.set_lighting(v),
            EeGfxRasterOpKind::LightColor => super::gfxops_direct::light_set_color([f[0], f[1], f[2]]),
            EeGfxRasterOpKind::LightIntensity => super::gfxops_direct::light_set_intensity(f[0]),
            EeGfxRasterOpKind::LightDirection => super::gfxops_direct::light_set_direction([f[0], f[1], f[2]]),
            EeGfxRasterOpKind::AddLight => super::gfxops_direct::rast_light(false),
            EeGfxRasterOpKind::UpdateLight => super::gfxops_direct::rast_light(true),
        };
    }
}

// ---------------------------------------------------------------------------------------------- the raster table

/// The raster table's fog_factor: `GetFogFactor` at a point.
///
/// # Safety
/// `location` is a readable point (three floats).
pub fn ee_gamecpp_ro_fog_factor(location: Ge3DPoint, fog: u32) -> f32 {
    super::picker::fog_factor(location, fog as u32)
}

/// The raster table's depth_range: the main viewport's depth range, then the viewport set on the rasterizer.
pub fn ee_gamecpp_ro_depth_range(near_z: f32, far_z: f32) {
    let viewport = super::rast::frame_viewport_mut();
    ee_ge_viewport_set_depth_range(viewport, near_z, far_z);
    rast().set_viewport(viewport);
}

/// The raster table's screen_point: EEROUnits.cpp's GetScreenPoint.
pub fn ee_gamecpp_ro_screen_point(point: Ge3DPoint) -> (f32, f32) {
    let out = ee_render::gfx::ffi::ee_gfx_units_screen_point(super::rast::frame_viewport_mut(), orthographic(), point);
    (out.x, out.y)
}

/// The raster table's draw_text (EEE3DGoal::DrawPass3, 0xf13db): centred transparent Tahoma 10 at a point, clipped
/// to the viewport.
pub fn ee_gamecpp_ro_draw_text(x: f32, y: f32, text: *const u8, red: f32, green: f32, blue: f32) {
    let rect = view_rectangle(rast().viewport());
    let text_bytes = super::cstr_bytes(text.cast());
    super::ro_models::record_label(text_bytes, x, y, [red, green, blue], 3, &[rect]);
}

/// The raster table's screen_line (EEE3DMarchingLine::DrawPass4, 0xf3c68): a GELine between two screen points, its
/// opacity per vertex.
pub fn ee_gamecpp_ro_screen_line(x0: f32, y0: f32, x1: f32, y1: f32, opacity0: f32, opacity1: f32) -> i32 {
    super::gfxops_direct::draw_screen_line(x0, y0, x1, y1, opacity0, opacity1)
}

/// The raster table's rear_clipping: the main viewport's rear clipping distance set, the old one answered.
pub fn ee_gamecpp_ro_rear_clipping(distance: f32) -> f32 {
    let viewport = super::rast::frame_viewport_mut();
    let old = viewport.rear_clipping_distance;
    ee_ge_viewport_set_rear(viewport, distance);
    old
}

/// EEPostGraphicsAll (`all`) / EEResetGraphicsValues: the game's render objects posted to the graphics thread, the
/// user interface's last (left out of the reset).
pub fn ee_gamecpp_ro_post_render_objects(all: bool) {
    crate::rts::render_objects::post_clear();
    for k in 0..if all { 6 } else { 5 } {
        crate::rts::render_objects::post_push(k);
    }
}

// ---------------------------------------------------------------------------------------------- the render lists

/// The fill's host (ee_gfx fill.rs FillHost): reads directly from the held `&ee_sim::World` so no callback
/// re-enters `with_world`.
struct GameFill<'a>(&'a ee_sim::World);

impl<'a> GameFill<'a> {
    fn unit_rec(&self, unit: u64) -> &'a ee_sim::world::unit::Unit {
        self.0.units().get_by_handle(unit).expect("live unit")
    }
    fn complex_rec(&self, unit: u64) -> &'a ee_sim::world::unit::Unit {
        let u = self.unit_rec(unit);
        u.unit.mComplexUnit.and_then(|id| self.0.units().get(id)).unwrap_or(u)
    }
    fn complex_handle(&self, unit: u64) -> u64 {
        let u = self.unit_rec(unit);
        u.unit.mComplexUnit.and_then(|id| self.0.units().handle_of(id)).unwrap_or(unit)
    }
    fn player_rec(&self, player: u64) -> Option<&'a ee_sim::world::player::Player> {
        let id = self.0.player_id_of_addr(player as usize)?;
        self.0.player(id)
    }
}

impl FillHost for GameFill<'_> {
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32
    }
    fn model_frames(&mut self, object: u64, index: u64) -> u64 {
        super::gfxops_direct::gobj_frame_count(object as P, index as usize) as u64
    }
    fn water_tile(&mut self, x: i32, y: i32) -> bool {
        super::rast::world_terrain().is_water_tile(x as u32, y as u32)
    }
    fn valid_tile(&mut self, x: i32, y: i32) -> bool {
        crate::gamecpp::gameops_direct::mesh_valid_tile(0, &[x as i64, y as i64], &[]) != 0
    }
    fn ground_z(&mut self, point: [f32; 3]) -> f32 {
        ground_z(point)
    }
    fn physical_scale(&mut self, unit: u64) -> f32 {
        self.complex_rec(unit).physical_model.scale
    }
    fn physical_frame(&mut self, unit: u64) -> u32 {
        self.complex_rec(unit).physical_model.frame as u32
    }
    fn tint(&mut self, unit: u64) -> EeGfxColor {
        let mc = self.complex_rec(unit).complex.mColor;
        color([mc.red, mc.green, mc.blue])
    }
    fn side_part(&mut self, unit: u64) -> bool {
        let g = self.complex_rec(unit);
        let (next, previous) = (g.complex.mNextPart, g.complex.mPreviousPart);
        previous.is_some()
            && match next {
                None => true,
                Some(nid) => self.0.units().get(nid).expect("live gate next").complex.mNextPart.is_none(),
            }
    }
    fn land_building(&mut self, class: u64) -> bool {
        ee_sim::world::ClassView::from_world_handle(self.0, class).is_some_and(|c| c.land_building())
    }
    fn ground_location(&mut self, class: u64, mut point: [f32; 3]) -> [f32; 3] {
        use ee_sim::units::cls_dispatch::{EE_UNITS_BODY_GROUND_LOCATION, EE_UNIT_CLASS_BODIES};
        if let Some(cls) = self.0.unit_classes().by_handle(class) {
            let cat = cls.fields.mCategory as usize;
            let chosen = if cat < 256 { EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_GROUND_LOCATION][cat] } else { 0 };
            let ut = cls.fields.mUnitType as i64;
            match chosen {
                1 => point[2] = 0.0,
                2 => {
                    if point[2] < 0.0 {
                        point[2] = 0.0;
                    }
                }
                3 => point[2] = cls.fields.mCruiseAltitude,
                4 => {
                    if ut == 0x234 {
                        point[2] = 0.0;
                    }
                }
                5 => {
                    if ut == 0x24 || ut == 0x41 {
                        point[2] = 0.0;
                    } else {
                        point[2] += 0.001;
                    }
                }
                6 => {
                    let mz = self.mesh_z(point[0], point[1]);
                    if mz >= point[2] {
                        point[2] = mz;
                    }
                }
                _ => {}
            }
        }
        point
    }
    fn group_contains(&mut self, player: u64, unit: u64) -> bool {
        let complex = self.complex_handle(unit);
        let Some(p) = self.player_rec(player) else { return false };
        let g = p.objects.mSelectedGroup.raw() as u64;
        self.0.groups().get_raw(g).is_some_and(|gr| gr.units.contains(&complex))
    }
    fn parts(&mut self, out: *mut EeGfxFillUnit, unit: u64) {
        let ru = list_unit(out);
        let cx = &self.complex_rec(unit).complex;
        let object = Gobj(ru.head.source as usize);
        let turrets = object.num_parts();
        ru.turret_angles.resize(turrets, 0.0);
        ru.turret_models.resize(turrets, 0);
        for i in 0..turrets {
            ru.turret_angles[i] = cx.mTurretAngles[i];
            ru.turret_models[i] = object.turret_model(i);
        }
        let orbitals = cx.mOrbitals.len();
        ru.orbital_angles.resize(orbitals, 0.0);
        ru.orbital_models.resize(orbitals, 0);
        for (i, o) in cx.mOrbitals.iter().enumerate() {
            ru.orbital_angles[i] = o.angle;
            ru.orbital_models[i] = o.model;
        }
        let wheels = cx.mWheels.len();
        ru.wheel_angles.resize(wheels, 0.0);
        ru.wheel_models.resize(wheels, 0);
        for (i, w) in cx.mWheels.iter().enumerate() {
            ru.wheel_angles[i] = w.angle;
            ru.wheel_models[i] = w.model;
        }
    }
    fn bars_resize(&mut self, out: *mut EeGfxFillUnit, count: usize) {
        list_unit(out).health_bars.resize(count, 0.0);
    }
    fn bars_set(&mut self, out: *mut EeGfxFillUnit, index: usize, value: f32) {
        list_unit(out).health_bars[index] = value;
    }
    fn bars_clear(&mut self, out: *mut EeGfxFillUnit) {
        list_unit(out).health_bars.clear();
    }
    fn name_clear(&mut self, out: *mut EeGfxFillUnit) {
        list_unit(out).set_name(&[]);
    }
    fn name_from_stats(&mut self, out: *mut EeGfxFillUnit, unit: u64) {
        let stats = ee_sim::ids::StatsHandle::opt_raw(self.unit_rec(unit).unit.mStats);
        list_unit(out).set_name(&super::wstr::bytes(stats + ee_sim::world::UnitClassUpgrade::NAME_REC_OFFSET));
    }
    fn select(&mut self, out: *mut EeGfxFillUnit) {
        super::ro_lists::select_unit(std::ptr::from_mut(list_unit(out)) as usize);
    }
    fn point_at(&mut self, out: *mut EeGfxFillUnit) {
        super::ro_lists::set_selected_unit(std::ptr::from_mut(list_unit(out)) as usize);
    }
    fn label(&mut self, out: *mut EeGfxFillUnit, player: u64) {
        let Some(p) = self.player_rec(player) else { return };
        let bytes = if !p.is_human() && !p.civilization.mUnchanged {
            p.civilization.mName.as_obj().bytes().to_vec()
        } else {
            p.names.mName.bytes_vec()
        };
        super::ro_lists::set_label(std::ptr::from_mut(list_unit(out)) as usize, &bytes);
    }
    #[cfg_attr(test, allow(unused_mut, unused_variables))]
    fn morale(&mut self, unit: u64) -> EeGfxFillMorale {
        let mut morale = EeGfxFillMorale::default();
        let list = &self.complex_rec(unit).complex.mAffectingAreaEffects;
        // the area effects' readers are game-only modules (screens civ_direct, area_effect_ffi)
        #[cfg(not(test))]
        for &item in list.items() {
            let effect = item as usize;
            let template =
                crate::screens::civ_direct::ae_template_fields(crate::screens::civ_direct::ae_template(effect));
            let kind = super::records::at_head_mut::<ee_sim::tech::area_effect::EeAreaEffectTemplateFields>(
                template as usize,
                0,
            )
            .mKind;
            if RO_AE_MORALE.contains(&(kind as i64)) {
                morale.found = true;
                morale.strength = crate::screens::area_effect_ffi::ee_screens_ae_strength(effect) as i32 as u32;
                break;
            }
        }
        morale
    }
    fn scaffolding(&mut self, player: i32, class: u64) -> u64 {
        let Some(cls) = self.0.unit_classes().by_handle(class) else { return 0 };
        let Some(scaffolding) = cls.links.mScaffoldingClass else { return 0 };
        let Some(pid) = ee_sim::ids::PlayerId::from_index(player as usize) else { return 0 };
        let Some(p) = self.0.player(pid) else { return 0 };
        let upgrade = p.objects.upgrades.get(usize::from(scaffolding.raw())).copied().unwrap_or(0) as P;
        super::records::stats_links(upgrade).mModel.raw() as u64
    }
    fn unit(&mut self, world: &ee_sim::World, id: i32) -> u64 {
        u32::try_from(id)
            .ok()
            .and_then(|raw| world.units().id_by_saved(ee_sim::ids::SavedUnitId::new(raw)))
            .and_then(|uid| world.units().handle_of(uid))
            .unwrap_or(0)
    }
    fn waypoint(&mut self, world: &ee_sim::World, carrier: u64, x: i32, y: i32) -> EeGfxFillPoint {
        let mut point = EeGfxFillPoint::default();
        if let Some(uid) = world.units().id_of_handle(carrier) {
            if let Some(waypoint) = ee_sim::units::waypoints::waypoint_at_tile_in(world, uid, x, y) {
                point.found = true;
                point.point = waypoint.location;
            }
        }
        point
    }
}

/// `theMap->GetGroundPoint(point)`'s z.
fn ground_z(point: [f32; 3]) -> f32 {
    let p = Ge3DPoint::new(point[0], point[1], point[2]);
    super::map::world_ground_point(&p).z
}

/// The fill's frame (EEFillFrame): the frame state and the render globals.
fn fill_frame(info: &FrameInfo) -> EeGfxFillFrame {
    let (picked, picked_count) = with_pools(|p| (p.picked.as_ptr(), p.picked.len()));
    let sea_level = with_env(|e| e.sea_level);
    EeGfxFillFrame {
        yaw: info.yaw,
        free_camera: crate::gamecpp::globals::get!(gFreeCamera),
        sway_clock: SWAY_CLOCK.load(Relaxed),
        player: crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as u64,
        map: crate::gamecpp::records::world_rts(world()).mMap as u64,
        picked: if picked_count == 0 { std::ptr::null() } else { picked },
        picked_count,
        world_player: crate::gamecpp::records::g_player(0) as u64,
        pointed: info.picked_unit as u64,
        music_follows_battle: music_follows_battle(),
        collision_spheres: super::globals::get!(gCollisionSphereMode) != 0,
        sea_level,
        space_turret_height: super::globals::get!(gSpaceTurretHeight),
        space_station_height: super::globals::get!(gSpaceStationHeight),
    }
}

/// A unit's opacity this frame (EERenderObject::GetUnitOpacity, the C++'s); whether it is drawn translucent.
fn unit_opacity(unit: P, opacity: *mut f32) -> bool {
    let show_hidden = with_env(|e| e.show_hidden_units);
    super::ro_raster::unit_opacity(unit, show_hidden, opacity)
}

/// A render map's insert: the units' (`objects` false) or the map objects' map `k` (0..2) by texture.
fn insert(objects: bool, k: i64, texture: P, item: P) {
    super::ro_lists::insert(objects, k, texture, item);
}

/// EERenderObject::FillUnit: a render unit for a unit, filed in the picker and the texture maps (the ambient
/// counters, the media, the priest tower's circle in the original's order; ee_gfx fill.rs makes every read and field
/// write between).
fn fill_unit(unit: P, out: P, map: i64, info: &mut FrameInfo) {
    let complex = crate::gamecpp::gameops_direct::un_get_complex(unit, &[], &[]) as usize;
    if complex != 0 {
        if info.ambient {
            super::ambient_io::game_count_unit(complex);
        }
    } else if info.ambient {
        super::ambient_io::game_count_tree(unit);
    }
    let source = crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize;
    list_unit_at(out).head.source = source as u64;
    super::media_load(source, true);
    let frame = fill_frame(info);
    let result = ee_sim::world::game_hooks::with_world(|sim_world| {
        let view = ee_sim::world::UnitView::from_world_handle(sim_world, unit as u64).expect("a unit");
        let head = core::ptr::from_mut(&mut super::records::at_head_mut::<EeGfxListUnit>(out, 0).head);
        let mut r = ee_render::gfx::fill::EeGfxFillUnitResult::default();
        exec_ro(RoCmd::FillUnitFields(sim_world, view, head, &frame, &mut r));
        r
    });
    info.fighting += result.fighting;
    if result.circle {
        let location = crate::gamecpp::records::with_unit(complex, |u| u.physical_model.location);
        let stats = crate::gamecpp::records::with_unit(unit, |u| ee_sim::ids::StatsHandle::opt_raw(u.unit.mStats));
        draw_ground_circle(&location, crate::gamecpp::records::stats(stats).mRange, 2);
    }
    let head = &list_unit_at(out).head;
    let (source2, opacity, animation, transformation) =
        (head.source2 as P, head.opacity, head.animation, head.transformation);
    if source2 != 0 {
        super::media_load(source2, true);
    }
    picker_add(unit, &transformation, opacity);
    insert(false, map, ee_render::gfx::effect_reads::Gobj(source).texture(animation as usize), out);
    if complex != 0 && !super::records::with_unit(complex, |u| u.complex.mIsFoundation) {
        insert(false, 2, ee_render::gfx::effect_reads::Gobj(source).shadow_texture(), out);
    }
}

/// EERenderObject::FillObject: a render object for a map object (a class with mIsTree), filed by texture, in the
/// picker and in the shadow lists (ee_gfx fill.rs makes the reads and field writes).
fn fill_object(unit: P, out: P, map: i64, info: &mut FrameInfo) {
    let mut transformation = GeTransformation::default();
    if info.ambient {
        super::ambient_io::game_count_tree(unit);
    }
    let object = crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize;
    fill_object_at(out).object = object as u64;
    super::media_load(object, true);
    let frame = fill_frame(info);
    let selected = ee_sim::world::game_hooks::with_world(|sim_world| {
        let view = ee_sim::world::UnitView::from_world_handle(sim_world, unit as u64).expect("a unit");
        fill_object_fields(sim_world, view, fill_object_at(out), &frame, &mut transformation, &mut GameFill(sim_world))
    });
    if selected {
        super::ro_lists::select_object(out);
    }
    let head = fill_object_at(out);
    let (index, opacity) = (head.model_index, head.opacity);
    insert(true, map, ee_render::gfx::effect_reads::Gobj(object).texture(index as usize), out);
    picker_add(unit, &transformation, opacity);
    insert(true, 2, ee_render::gfx::effect_reads::Gobj(object).shadow_texture(), out);
}

/// GetTileHasTree: whether any unit on a tile is a map object (its class has mIsTree).
fn tile_has_tree(tile: P) -> bool {
    let mut result = false;
    if tile != 0 {
        let mut node = super::map::tile_first_node(tile);
        while node != 0 && !result {
            result = super::unit_class_of(super::map::node_unit(node)).mIsTree;
            node = super::map::node_next(node);
        }
    }
    result
}

/// EERenderObject::FillDoppelgangerObject: a render object for a remembered map object on a tile the current player
/// cannot see, when the pool has room and the model is in the view.
fn fill_doppelganger_object(d: P, out: P, x: i32, y: i32, info: &FrameInfo) {
    let unit = crate::gamecpp::records::dop::unit(d);
    let class = crate::gamecpp::records::unit_class(unit);
    let scale = crate::gamecpp::records::uc(class).mScale;
    let id = super::unit_id(unit) as i32;
    let size = (crate::gamecpp::records::uc(class).mTileSize as i64) as i32;
    let place = capture::object_place(id, size, x as i32, y as i32);
    let z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[place.0, place.1]) as f32;
    let t = placed(info.yaw, place.0, place.1, z);
    let model =
        ee_render::gfx::effect_reads::Gobj(dop::model(d)).model(crate::gamecpp::records::dop::animation(d) as usize);
    if object_count() >= RO_OBJECT_POOL || !model_in_view(model, &t, scale) {
        return;
    }
    let maximum = super::records::stats(dop::upgrade(d)).mMaxHitPoints;
    let hit_points = crate::gamecpp::records::dop::hit_points(d);
    let object = dop::model(d);
    {
        let head = fill_object_at(out);
        head.location = [place.0, place.1, z];
        head.model_scale = scale;
        head.health = hit_points as f32 / maximum as f32;
        head.is_fogged = true;
        head.opacity = 1.0;
        head.model_scale = capture::object_scale(super::unit_id(unit) as i32) * scale;
        head.object = object as u64;
    }
    super::media_load(object, true);
    let shadowed =
        !tile_has_tree(crate::gamecpp::gameops_direct::map_tile(0, &[x as i64 - 1, y as i64 - 1], &[]) as usize)
            || !tile_has_tree(crate::gamecpp::gameops_direct::map_tile(0, &[x as i64 + 1, y as i64 + 1], &[]) as usize);
    let (shadow_scale, f1c) =
        if shadowed { (super::records::uc(class).mShadowScale, super::records::uc(class).mL170) } else { (0.0, 0.0) };
    let index = i64::from(crate::gamecpp::records::dop::animation(d)) as u32;
    let frame = crate::gamecpp::records::dop::frame(d) as u32;
    let frames = super::gfxops_direct::gobj_frame_count(object, index as usize);
    {
        let head = fill_object_at(out);
        head.scale = shadow_scale;
        head.f1c = f1c;
        head.model_index = index;
        head.current_frame = frame;
        head.next_frame = frame;
        if frame.wrapping_add(1) < frames {
            head.current_frame = frame.wrapping_add(1);
            head.fraction = capture::sway_fraction(SWAY_CLOCK.load(Relaxed), super::unit_id(unit) as i32);
        } else {
            head.fraction = 0.0;
        }
    }
    if info.ambient {
        super::ambient_io::game_count_tree(unit);
    }
    insert(true, 0, ee_render::gfx::effect_reads::Gobj(object).texture(0), out);
    picker_add(unit, &t, 1.0);
    insert(true, 2, ee_render::gfx::effect_reads::Gobj(object).shadow_texture(), out);
    set_object_count(object_count() + 1);
}

/// EERenderObject::FillDoppelgangerUnit: a render unit for a remembered unit on a tile the current player cannot
/// see, when the pool has room and the model is in the view: the remembered location (or the tile's centre on the
/// ground), the class's orientation flag and the model; the render unit's fields, the ground height (0 over water) and
/// the build progress scale.
fn fill_doppelganger_unit(d: P, out: P, map: i64, x: i32, y: i32, info: &FrameInfo) {
    let unit = crate::gamecpp::records::dop::unit(d);
    let class = crate::gamecpp::records::unit_class(unit);
    let scale = dop::scale(d);
    let mut t = GeTransformation::default();
    if crate::gamecpp::records::dop::is_complex(d) {
        crate::gamecpp::records::dop::transformation(d, &mut t);
    } else {
        t = GeTransformation::IDENTITY;
        let size = (crate::gamecpp::records::uc(class).mTileSize as i64) as i32 as f32;
        let px = size * 0.5 + x as f32;
        let py = size * 0.5 + y as f32;
        let pz = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[px, py]) as f32;
        set_position(&mut t, px, py, pz);
    }
    if (crate::gamecpp::records::uc(class).mFacesCamera as i64) != 0 {
        t.set_orientation(RotationOrder::Ypr, info.yaw, 0.0, 0.0);
    }
    if (crate::gamecpp::records::uc(class).mFacesCamera as i64) != 0 {
        t.set_orientation(RotationOrder::Ypr, info.yaw, 0.0, 0.0);
    }
    let model =
        ee_render::gfx::effect_reads::Gobj(dop::model(d)).model(crate::gamecpp::records::dop::animation(d) as usize);
    if unit_count() >= RO_UNIT_POOL || !model_in_view(model, &t, scale) {
        return;
    }
    let foundation = crate::gamecpp::records::dop::is_foundation(d);
    let shadow_scale = if !foundation { super::records::uc(class).mShadowScale } else { 0.0 };
    let ff4 = super::records::uc(class).mL170;
    {
        let u = list_unit_at(out);
        u.head.info = class as u64;
        u.head.category = (crate::gamecpp::records::uc(class).mCategory as i64) as i32;
        u.head.unit_class_index = super::records::uc(class).mUnitType as i32 as u32;
        u.head.l118 = (crate::gamecpp::records::uc(class).mFamily as i64) as i32;
        u.head.shadow_scale = shadow_scale;
        u.head.ff4 = ff4;
        u.set_name(&[]);
    }
    let player_color = player_color(dop::player(d));
    let source = dop::model(d);
    {
        let head = &mut list_unit_at(out).head;
        head.source2 = 0;
        head.player_color = player_color;
        head.area_effect_strength = 0;
        head.scale = scale;
        head.opacity = 1.0;
        head.is_tinted = false;
        head.has_sub_model_offset = false;
        head.grid_size = (crate::gamecpp::records::uc(class).mTileSize as i64) as i32;
        head.is_fogged = true;
        head.source = source as u64;
    }
    if !crate::gamecpp::records::dop::is_built(d) && crate::gamecpp::records::dop::hit_points(d) > 1 {
        let player_id = list_unit_at(out).head.player_id;
        let source2 = scaffolding_model(class, player_id as usize);
        list_unit_at(out).head.source2 = source2 as u64;
        if source2 != 0 {
            super::media_load(source2, true);
        }
    }
    super::media_load(source, true);
    let water = super::rast::world_terrain().is_water_tile(um::floor(t.x()) as u32, um::floor(t.y()) as u32);
    let ground = if water && t.z() >= 0.0 { 0.0 } else { ground_z([t.x(), t.y(), t.z()]) };
    if !crate::gamecpp::records::dop::is_built(d) && crate::gamecpp::records::dop::hit_points(d) != 1 {
        let maximum = super::records::stats(dop::upgrade(d)).mMaxHitPoints;
        let hit_points = crate::gamecpp::records::dop::hit_points(d);
        t.scale(1.0, 1.0, hit_points as f32 / maximum as f32);
    }
    let frame = crate::gamecpp::records::dop::frame(d) as u32;
    let animation = i64::from(crate::gamecpp::records::dop::animation(d)) as i32;
    {
        let head = &mut list_unit_at(out).head;
        head.transformation = t;
        head.ground_z = ground;
        head.current_frame = frame;
        head.next_frame = frame;
        head.fraction = 0.0;
        head.animation = animation;
        head.command_type = 0;
    }
    picker_add(unit, &t, 1.0);
    insert(false, map, ee_render::gfx::effect_reads::Gobj(source).texture(0), out);
    insert(false, 2, ee_render::gfx::effect_reads::Gobj(source).shadow_texture(), out);
    set_unit_count(unit_count() + 1);
}

/// EERenderObject::FillGhostRecords: a render record for every ghost unit, when the ghost units changed.
fn fill_ghost_records() {
    let mut record = EeGfxListGhost::default();
    super::ghost_lock(true);
    if super::globals::get!(gGhostUnitsChanged) {
        for i in 0..ee_sim::app::ghosts::count() {
            let ghost = ee_sim::app::ghosts::at(i);
            let g = crate::gamecpp::records::ghost(ghost);
            let upgrade = super::records::player_upgrade(
                g.mPlayer as P,
                crate::gamecpp::records::uc(g.mUnitClass as P).mUnitType,
            );
            let source = super::records::stats_links(upgrade).mModel.raw();
            record.unit.head.source = source as u64;
            super::media_load(source, true);
            let class = super::records::ghost(ghost).mUnitClass as P;
            let player_color = player_color(g.mPlayer as P);
            // SAFETY: EEGhostUnit's mTransformation, right after its record (EEGraphics.cpp asserts it)
            let mut t = *super::records::at_head_mut::<GeTransformation>(ghost, std::mem::size_of_val(g));
            t.m[2][3] += 0.001;
            let unit_type = super::records::uc(class).mUnitType as i32 as i64;
            if unit_type == RO_TYPE_SPACE_TURRET {
                t.m[2][3] += super::globals::get!(gSpaceTurretHeight);
            } else if unit_type == RO_TYPE_ORBITAL_STATION {
                t.m[2][3] += super::globals::get!(gSpaceStationHeight);
            }
            let frame = (crate::gamecpp::records::ghost(ghost).mFrame as i64) as u32;
            record.unit.head.fraction = 0.0;
            record.unit.head.current_frame = frame;
            record.unit.head.next_frame = frame;
            record.unit.head.animation = (crate::gamecpp::records::ghost(ghost).mAnimation as i64) as i32;
            record.unit.head.source2 = 0;
            record.unit.head.is_fogged = false;
            record.unit.head.scale = super::records::stats(upgrade).mScale;
            record.unit.head.can_place = (crate::gamecpp::records::ghost(ghost).mCanPlace as i64) != 0;
            record.unit.head.grid_size = (crate::gamecpp::records::uc(class).mTileSize as i64) as i32;
            record.unit.head.player_color = player_color;
            record.unit.head.info = class as u64;
            record.unit.head.category = (crate::gamecpp::records::uc(class).mCategory as i64) as i32;
            record.unit.head.is_tinted = false;
            record.unit.head.has_sub_model_offset = false;
            record.unit.head.transformation = t;
            let g = crate::gamecpp::records::ghost(ghost);
            (record.tile_x, record.tile_y) = (g.mTileX, g.mTileY);
            for (x, row) in g.mFootprint.iter().enumerate() {
                for (y, &cell) in row.iter().enumerate() {
                    record.cells[x][y] = cell as u8;
                    record.heights[x][y] = g.mHeights[x * 12 + y];
                }
            }
            with_pools(|p| p.ghosts.push(record.clone()));
        }
    }
    super::ghost_lock(false);
}

/// The unit picker's and the drawn set's questions of IsUnitDrawn (ee_gfx fill.rs, walk.rs).
struct DrawnAsk<'a> {
    unit: P,
    drawn: &'a mut BTreeSet<P>,
}

fn drawn_ask<'a>(ask: *mut c_void) -> &'a mut DrawnAsk<'a> {
    // SAFETY: the DrawnAsk of is_unit_drawn's call
    super::records::at_head_mut(ask as usize, 0)
}

fn drawn_first(ask: *mut c_void) -> bool {
    let ask = drawn_ask(ask);
    ask.drawn.insert(ask.unit)
}

fn drawn_complex(ask: *mut c_void) -> bool {
    let cx = super::records::complex_of(drawn_ask(ask).unit);
    let placed = super::records::with_unit(cx, |u| {
        let pm = &u.physical_model;
        ee_render::ge::modobj::PlacedModel {
            location: pm.location,
            model: pm.model as *mut _,
            scale: pm.scale,
            frame: pm.frame,
        }
    });
    placed_visible(&placed)
}

fn drawn_model(ask: *mut c_void, x: f32, y: f32) -> bool {
    let unit = drawn_ask(ask).unit;
    let z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32;
    let yaw = camera_yaw();
    let t = placed(yaw, x, y, z);
    let model =
        ee_render::gfx::effect_reads::Gobj(crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize)
            .model(0);
    let stats = super::records::with_unit(unit, |u| ee_sim::ids::StatsHandle::opt_raw(u.unit.mStats));
    model_in_view(model, &t, super::records::stats(stats).mScale)
}

/// EERenderObject::IsUnitDrawn: the unit is seen by the current player (or the free camera) and in the view; a unit
/// whose footprint spans several tiles counts once (`drawn`).
fn is_unit_drawn(unit: P, tile: P, drawn: &mut BTreeSet<P>, player: P, free_camera: bool) -> bool {
    let mut ask = DrawnAsk { unit, drawn };
    let mut host = EeGfxDrawnHost {
        context: core::ptr::from_mut(&mut ask).cast(),
        first_drawn: drawn_first,
        complex_in_view: drawn_complex,
        model_in_view: drawn_model,
    };
    let (units, objects) = (unit_count(), object_count());
    // SAFETY: the graphics thread under the world's read lock, the unit, tile and player live
    exec_ro(RoCmd::FillUnitDrawn(unit as u64, tile as u64, player as u64, free_camera, units, objects, &mut host)) != 0
}

/// `UIControlAs<EEUICSelectUnits>(control, EeUiControlKind::SelectUnits)`: the control, or 0 for none of that kind.
fn select_units_of(control: *mut c_void) -> P {
    if ee_ui::direct::control_is(control, ee_ui::controlobj::EeUiControlKind::SelectUnits) {
        control as P
    } else {
        0
    }
}

/// EERenderObject::FillRenderLists: the frame's render lists: the pools reset, the units picked, the visible tiles
/// walked (units, map objects, remembered ones), the ghost units, then the music intensity and the ambient sounds.
pub fn ee_gamecpp_ro_fill_render_lists(ro: *mut c_void) {
    let mut drawn: BTreeSet<P> = BTreeSet::new();
    let mut doppelgangers: BTreeSet<P> = BTreeSet::new();
    let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let selection = select_units_of(ee_ui::direct::control(crate::screens::ui_objects::main_game_form(), 28)); // kMainGameSelectUnits
    let mut info = FrameInfo { picked_unit: 0, yaw: 0.0, fighting: 0.0, frame: 0, ambient: false };
    let mut count = 0.0f32;
    let time = now();
    if super::globals::get!(gB529068) {
        return;
    }
    {
        let (mut clock, mut last) = (SWAY_CLOCK.load(Relaxed), SWAY_LAST.load(Relaxed));
        capture::sway_tick(&mut clock, &mut last, time as u32);
        SWAY_CLOCK.store(clock, Relaxed);
        SWAY_LAST.store(last, Relaxed);
    }
    ee_gamecpp_ro_fn10e8d1(ro);
    unload_render_objects();
    unload_render_units();
    for line in with_pools(|p| std::mem::take(&mut p.lines)) {
        // SAFETY: the line's referenced texture
        super::release_counted(line.texture as P);
    }
    clear_lists();
    unload_ghost_records();
    with_pools(|p| p.label_unit = 0);
    let free_camera = crate::gamecpp::globals::get!(gFreeCamera);
    // the units in a drawn selection box (the main game's, else the editor's or its trigger tab's)
    let pick = |selection: P, player: P| {
        let rectangle = super::gfxops_direct::selection_rectangle(selection) as *const c_void;
        // SAFETY: the game's picker, the box's rectangle, a live player or none
        let mut ids = Vec::new();
        exec_ro(RoCmd::PickIds(picker() as P, rectangle, player == 0, player as *mut c_void, &mut ids));
        with_pools(|p| p.picked = ids.into_iter().map(|id| id as u32).collect());
    };
    if !free_camera {
        if super::selection_is_drawn(selection) {
            pick(selection, player);
        } else {
            with_pools(|p| p.picked.clear());
        }
    } else {
        let editor = super::editor_select_units();
        let trigger = select_units_of(ee_ui::direct::form_call(
            crate::screens::ui_objects::editor_form(),
            ee_ui::formobj::EeUiFormCall::ControlById,
            crate::screens::editor_ids::EE_SCREENS_SE_TS_OBJECT_SELECT_UNITS as isize,
            0,
        ) as *mut c_void);
        if editor != 0 && super::selection_is_drawn(editor) {
            pick(editor, 0);
        } else if trigger != 0 && super::selection_is_drawn(trigger) {
            pick(trigger, 0);
        } else {
            with_pools(|p| p.picked.clear());
        }
    }
    info.fighting = 0.0;
    if !free_camera {
        info.ambient = super::ambient_io::game_count_frame();
    } else {
        info.ambient = false;
    }
    let direction = camera_direction();
    info.yaw = um::um_arctan2(-direction.x, direction.y) - RO_YAW_OFFSET;
    {
        let ticks = if super::globals::get!(gB529065) {
            None
        } else {
            Some((crate::gamecpp::records::g_physics_rts().mTicksRun as i64) as u32)
        };
        let mut counter = FRAME_COUNTER.lock().unwrap();
        *counter = ticks.unwrap_or(*counter).wrapping_add(1);
        info.frame = *counter;
    }
    // port (R5a.3): no reference: the unit is only compared and read while the world's lock is held
    info.picked_unit = if !free_camera {
        let at = pointer_position();
        // SAFETY: the game's picker, the pointer's position
        exec_ro(RoCmd::PickerPick(picker(), &at.x)) as P
    } else {
        0
    };
    if info.picked_unit != 0 && super::records::with_unit(info.picked_unit, |u| u.unit.mHitPoints) <= 0 {
        info.picked_unit = 0;
    }
    super::picker::lock_default(true);
    crate::gamecpp::sim_calls::picker_reset();
    for &[y, first, last] in world_render_terrain().visible_rows() {
        for x in first..=last {
            let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
            if !super::map::tile_visible_to(tile, player) && !free_camera {
                continue;
            }
            let mut node = super::map::tile_first_node(tile);
            while node != 0 {
                let mut unit = super::map::node_unit(node);
                if crate::gamecpp::records::un(unit).mComplexUnit.is_some() {
                    unit = crate::gamecpp::records::with_units(|units| {
                        crate::gamecpp::records::outer_part_in(units, unit)
                    });
                }
                loop {
                    if is_unit_drawn(unit, tile, &mut drawn, player, free_camera)
                        && !super::picker::ee_gamecpp_picker_contains(picker(), unit as *mut c_void)
                    {
                        if !super::unit_class_of(unit).mIsTree {
                            if crate::gamecpp::records::un(unit).mComplexUnit.is_some() {
                                count += 1.0;
                            }
                            let idx = unit_count();
                            let out = unit_at(idx as usize) as P;
                            let translucent = unit_opacity(unit, &mut list_unit_at(out).head.opacity);
                            fill_unit(unit, out, translucent as i64, &mut info);
                            set_unit_count(idx + 1);
                        } else {
                            let idx = object_count();
                            let out = object_at(idx as usize) as P;
                            let translucent = unit_opacity(unit, &mut fill_object_at(out).opacity);
                            fill_object(unit, out, translucent as i64, &mut info);
                            set_object_count(idx + 1);
                        }
                    }
                    unit = if crate::gamecpp::records::un(unit).mComplexUnit.is_some() {
                        super::records::with_units(|units| {
                            let cx_id = units.get_by_handle(unit as u64)?.unit.mComplexUnit?;
                            let next = units.get(cx_id)?.complex.mNextPart;
                            Some(units.handle_of_opt(next) as P)
                        })
                        .unwrap_or(0)
                    } else {
                        0
                    };
                    if unit == 0 {
                        break;
                    }
                }
                node = super::map::node_next(node);
            }
            if !super::map::tile_seen_by(tile, player) && !free_camera {
                for &d in super::map::tile_doppelgangers(tile) {
                    if crate::gamecpp::records::dop::viewer(d) != player {
                        continue;
                    }
                    let unit = crate::gamecpp::records::dop::unit(d);
                    if crate::gamecpp::gameops_direct::un_tile_node(unit, &[], &[]) as usize != 0
                        && super::records::with_unit(super::records::complex_of(unit), |u| u.complex.mIsFoundation)
                        && crate::gamecpp::records::dop::player(d) != player
                    {
                        continue;
                    }
                    if super::unit_class_of(unit).mTileSize > 1 && !doppelgangers.insert(d) {
                        continue;
                    }
                    if !super::unit_class_of(unit).mIsTree {
                        let out = unit_at(unit_count() as usize) as P;
                        let map = i64::from(super::unit_class_of(unit).mIsObstacle);
                        fill_doppelganger_unit(d, out, map, x, y, &info);
                    } else {
                        let out = object_at(object_count() as usize) as P;
                        fill_doppelganger_object(d, out, x, y, &info);
                    }
                }
            }
        }
    }
    super::picker::lock_default(false);
    fill_ghost_records();
    // port (R5a.3): what EEROUnits::DrawUnitModel read from the live unit after the lock was released, read here
    // with the same lookup (a pure one: the player's id table); the doppelgangers' render units keep the id their pool
    // slot had, as before
    for i in 0..unit_count() {
        let out = unit_at(i as usize) as P;
        let (class_index, id) = {
            let head = &list_unit_at(out).head;
            (head.unit_class_index, head.unit_id)
        };
        let second = class_index == RO_TYPE_ROBOTIC_FARM && {
            let live = super::map::world_unit(id as i64);
            live == 0 || super::records::with_unit(live, |u| u.unit.mHitPoints == 1)
        };
        list_unit_at(out).head.second_full_opacity = second;
    }
    // RFIL (TEST ONLY)
    super::ro_views::rc_fill(
        info.picked_unit,
        info.yaw,
        info.fighting,
        info.frame as u32,
        info.ambient,
        SWAY_CLOCK.load(Relaxed),
        count,
    );
    super::globals::set!(gB529068, true);
    let music_due = {
        let last = *MUSIC_LAST.lock().unwrap();
        music_follows_battle() && time.wrapping_sub(last) >= RO_MUSIC_PERIOD
    };
    if music_due {
        *MUSIC_LAST.lock().unwrap() = time;
        let manager = super::globals::get!(gMusicManager) as P;
        let current = super::records::at_head_mut::<EeGamecppMusicMembers>(manager, 0).mIntensity as u32;
        super::music_set_intensity(ee_render::gfx::walk::music_intensity(current, info.fighting, count) as u32);
    }
    if info.ambient {
        super::ambient_io::game_update();
    }
}

/// EERenderObject::DrawGroundCircle: a 50-segment ground circle of a radius around a location queued as a 3D line
/// with the area-effect texture (mode 2 only).
fn draw_ground_circle(location: &GeTransformation, radius: f32, mode: i32) {
    if mode == 1 || mode != 2 {
        return;
    }
    let texture = super::ro_views::area_effect_texture();
    super::rast::tex_reference(texture);
    // the 50 points on the ground and the first again, the strip's width: ee_gfx capture.rs
    let mut points = [Ge3DPoint::default(); RO_RING_POINTS];
    let ground = ee_render::gfx::effect_obj::ee_gfx_particle_ground();
    // SAFETY: the ground's answers and room for the ring's points
    let mut width = 0.0f32;
    exec_ro(RoCmd::CaptureGroundCircle(&ground, location.x(), location.y(), radius, points.as_mut_ptr(), &mut width));
    with_pools(|p| {
        p.lines.push(EeGfxListLine {
            points: points.iter().map(|p| [p.x, p.y, p.z, width]).collect(),
            texture,
            width: super::globals::get!(gU4E9330),
        });
    });
}

/// RFIL's world key (TEST ONLY; EERenderCapture.cpp's WorldKey): the fill's world as far as two runs can differ in it,
/// FNV-1a over the current player and its viewed units, every tile of the visible rows (its sight and remembered
/// units) and every unit on them (its id, hit points, resource, and a complex unit's location, frame, animation,
/// command, build state and selection).
pub fn ee_gamecpp_ro_world_key() -> u64 {
    let mut key = Fnv::new();
    let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    key.add(super::player_id(player) as u32);
    key.add(super::unit_id(super::pobj(player).mViewedUnit.raw()) as u32);
    key.add(super::unit_id(super::pobj(player).mSelectedViewedUnit.raw()) as u32);
    for &[y, first, last] in world_render_terrain().visible_rows() {
        for x in first..=last {
            let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
            key.add(x as u32);
            key.add(y as u32);
            let visible = super::map::tile_visible_to(tile, player);
            let seen = super::map::tile_seen_by(tile, player);
            key.add(visible as u32 | (seen as u32) << 1);
            key.add(super::map::tile_doppelgangers(tile).len() as u32);
            let mut node = super::map::tile_first_node(tile);
            while node != 0 {
                let unit = super::map::node_unit(node);
                key.add(super::unit_id(unit) as u32);
                key.add((crate::gamecpp::records::un(unit).mHitPoints as i64) as u32);
                key.add((crate::gamecpp::records::un(unit).mResourceAmount as i64) as u32);
                let complex = crate::gamecpp::records::complex_of(unit);
                if complex != 0 {
                    let command = ee_sim::ids::ActionHandle::opt_raw(crate::gamecpp::records::cx(complex).mCommand);
                    let location = super::records::with_unit(complex, |u| u.physical_model.location);
                    let kind = if command == 0 {
                        0
                    } else {
                        super::records::at_head_mut::<ee_sim::units::script::Action>(command as P, 0).kind
                    };
                    for row in location.m {
                        for v in row {
                            key.bytes(&v.to_le_bytes());
                        }
                    }
                    key.add(super::physical_frame(complex));
                    key.add((crate::gamecpp::records::cx(complex).mNextFrame as i64) as u32);
                    key.bytes(&crate::gamecpp::records::cx(complex).mAnimationFraction.to_le_bytes());
                    key.add((crate::gamecpp::records::cx(complex).mAnimation as i64) as u32);
                    key.add(kind);
                    let built = (crate::gamecpp::records::cx(complex).mIsBuilt as i64) != 0;
                    let selected = crate::gamecpp::sim_calls::selected_contains(player, complex as P);
                    key.add(built as u32 | (selected as u32) << 1);
                }
                node = super::map::node_next(node);
            }
        }
    }
    key.0
}

/// FNV-1a, 64 bits (RFIL's world key).
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(14695981039346656037)
    }
    fn bytes(&mut self, data: &[u8]) {
        for b in data {
            self.0 ^= *b as u64;
            self.0 = self.0.wrapping_mul(1099511628211);
        }
    }
    fn add(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }
}

// the member functions' forwarders (EERenderObject.cpp)

/// EERenderObject::FillUnit et al. are FillRenderLists' own; the scene's pieces the C++ still names.
pub fn ee_gamecpp_ro_light_fade(down: bool, frames: u32) {
    scene::start_fade(scene_fade(), down, frames as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_environment_mirrors_the_render_environment() {
        // ee/EERenderLists.h's offsets (the 32-bit long of the Windows build; LP64 moves the tail by four)
        assert_eq!(offset_of!(RenderEnv, terrain_ambient_color), 0x0c);
        assert_eq!(offset_of!(RenderEnv, color54), 0x54);
        assert_eq!(offset_of!(RenderEnv, unit_ambient_intensity), 0x60);
        assert_eq!(offset_of!(RenderEnv, camera_yaw), 0x84);
        assert_eq!(offset_of!(RenderEnv, show_hidden_units), 0x88);
        assert_eq!(offset_of!(RenderEnv, time_of_day_changed), 0x89 + size_of::<i32>());
    }

    #[test]
    fn the_frame_info_and_texture_description_mirror_the_cpp() {
        assert_eq!(offset_of!(FrameInfo, yaw), size_of::<usize>());
        assert_eq!(offset_of!(FrameInfo, frame), size_of::<usize>() + 8);
        assert_eq!(offset_of!(FrameInfo, ambient), size_of::<usize>() + 8 + size_of::<u32>());
        assert_eq!(offset_of!(TextureDescription, is_3d_renderable), 4 * size_of::<i32>());
        assert_eq!(offset_of!(TextureDescription, use_texture_pack), 4 * size_of::<i32>() + 4);
    }

    #[test]
    fn a_placed_model_faces_the_yaw_at_its_point() {
        let t = placed(0.0, 3.0, 4.0, 5.0);
        assert_eq!((t.x(), t.y(), t.z()), (3.0, 4.0, 5.0));
        assert_eq!(t.m[3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(t.m[0][0], 1.0);
        assert_eq!(t.m[1][1], 1.0);
    }

    #[test]
    fn a_pooled_render_unit_and_its_head_lead_back_to_each_other() {
        // the fills take the pool's render unit (`unit_at`), write its head and file the unit itself in the maps
        // (units_lists.rs indexes them by the unit's stride); list_unit goes back from the head
        let (first, unit) = (unit_at(0), unit_at(3));
        assert_eq!(unit as usize - first as usize, 3 * size_of::<EeGfxListUnit>());
        let head = unit.wrapping_byte_add(offset_of!(EeGfxListUnit, head)).cast::<EeGfxFillUnit>();
        assert!(core::ptr::eq(list_unit(head), unit));
    }

    #[test]
    fn the_world_key_is_fnv_1a() {
        let mut k = Fnv::new();
        k.bytes(b"a");
        assert_eq!(k.0, 0xaf63dc4c8601ec8c);
        let mut k = Fnv::new();
        k.add(1);
        let mut j = Fnv::new();
        j.bytes(&[1, 0, 0, 0]);
        assert_eq!(k.0, j.0);
    }

    #[test]
    fn the_cliff_textures_are_the_original_thirteen() {
        assert_eq!(RO_CLIFF_TEXTURES.len(), 13);
        assert_eq!(RO_CLIFF_TEXTURES[0].to_bytes(), b"textures\\spacecliff_1");
        assert_eq!(RO_CLIFF_TEXTURES[12].to_bytes(), b"textures\\cliffedge_5");
    }
}
