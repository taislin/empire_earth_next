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
use ee_render::gfx::walk::DrawnHost;
use ee_render::renderer::textures::AnimatedTextureId;

use ee_render::geval::viewport_ffi::ee_ge_viewport_set_camera;

use super::rast::{game_viewport, rast, rear_clipping, world_render_terrain, world_render_terrain_mut, world_terrain};
use super::records::{dop, read_unit_in, UnitKey};
use super::ro_lists::{object_at, object_count, set_object_count, set_unit_count, unit_at, unit_count, with_pools};
use super::{set_position, P};
use ee_sim::ids::UnitId;

/// `gMouse->mPosition`.
#[cfg(not(test))]
fn pointer_position() -> Ge2DPoint {
    ee_render::gfx::input_views::mouse_position().unwrap_or_default()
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
    super::global_objects::with_pref(|p| p.mMusicEnabled)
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
/// The space-cliff textures (was gU4E8EF0, 0x4e8ef0; the renderer's, loaded once by LoadCliffTextures and kept for
/// the session, handed to the terrain mesh).
pub(crate) static CLIFF_TEXTURES: Mutex<Vec<Option<AnimatedTextureId>>> = Mutex::new(Vec::new());
/// `sSceneInitialised` (0x529064) and the scene's bitmap `sU529060`
static SCENE_INITIALISED: AtomicBool = AtomicBool::new(false);
static SCENE_BITMAP: AtomicUsize = AtomicUsize::new(0);

/// Render environment and its scene state. Fade, fog and sunlight are copied
/// together for each lighting pass, before calling the renderer.
struct SceneEnvironment {
    env: RenderEnv,
    fade: EeGfxSceneFade,
    ambient: [f32; 3],
    fog: [f32; 3],
    sun: GeVector,
}

/// Original EERenderEnvironment fields in layout order.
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
pub(super) struct FrameInfo {
    pub(super) picked_unit: P,
    pub(super) yaw: f32,
    pub(super) fighting: f32,
    pub(super) frame: u32,
    pub(super) ambient: bool,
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
impl Default for SceneEnvironment {
    fn default() -> Self {
        Self {
            fade: EeGfxSceneFade::default(),
            ambient: RO_WHITE,
            fog: RO_WHITE,
            sun: GeVector::default(),
            env: RenderEnv {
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
            },
        }
    }
}

impl SceneEnvironment {
    fn reset_scene(&mut self) {
        self.env.time_of_day = -100.0;
        self.ambient = [0.663, 0.784, 1.0];
        scene::reset(&mut self.fade);
    }
}

static RENDER_ENV: std::sync::LazyLock<Mutex<SceneEnvironment>> = std::sync::LazyLock::new(Mutex::default);

fn with_env<R>(f: impl FnOnce(&mut SceneEnvironment) -> R) -> R {
    f(&mut RENDER_ENV.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `gRenderEnvironment.mCameraYaw` (the units' scene).
pub fn camera_yaw() -> f32 {
    with_env(|e| e.env.camera_yaw)
}

/// `gRenderEnvironment.mTimeOfDay` and `mCloudOffset` (the terrain's frame).
pub fn time_of_day_and_cloud_offset() -> (f32, f32) {
    with_env(|e| (e.env.time_of_day, e.env.cloud_offset))
}

/// Publish the terrain frame's fog and cloud state before its lighting pass.
pub(super) fn set_terrain_atmosphere(fog: EeGfxColor, offset: f32) {
    with_env(|e| {
        e.fog = rgb(fog);
        e.env.cloud_offset = offset;
    });
}

/// A C++ bool global by its address op.
/// `gOrthographicView`.
pub(crate) fn orthographic() -> bool {
    super::orthographic()
}

/// `gUnitPicker.AddUnit(unit, transformation, pixel size)`.
fn picker_add(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    unit: P,
    t: &GeTransformation,
    size: f32,
) {
    super::picker::add_unit(owner, camera, unit, t, size);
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
    VolumesVisible(
        &'a GeTransformation,
        f32,
        &'a ee_sim::world::unit::ModelVolumes,
        *mut ee_render::geval::viewport::GeViewport,
        bool,
    ),
    EffectQueuesClear(bool),
    EffectQueuesFill(&'a ee_sim::world::game_hooks::SharedWorld, &'a [[i32; 3]]),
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
            RoCmd::VolumesVisible(location, scale, volumes, vp, ortho) => {
                ee_render::ge::physical::volumes_visible(location, scale, volumes, &*vp, ortho) as usize
            }
            RoCmd::EffectQueuesClear(all) => {
                ee_render::gfx::effect_obj::ee_gfx_effect_queues_clear(all);
                0
            }
            RoCmd::EffectQueuesFill(session, rows) => {
                crate::sim_world::WorldScope::with_current(|scope| {
                    ee_render::gfx::effect_obj::ee_gfx_effect_queues_fill(
                        ee_render::gfx::effect_reads::EffectScope { world: scope.token(), session },
                        rows,
                    )
                });
                0
            }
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

/// `GEPhysicalModel::Intersects(gViewport, gOrthographicView)` (false without a model).
fn placed_visible(placed: &ee_render::model_cache::PlacedModel) -> bool {
    placed.visible(super::rast::game_viewport_ref(), orthographic()).unwrap_or(false)
}

/// `GEPhysicalModel(model, location, scale).Intersects(gViewport, gOrthographicView)`.
fn model_in_view(model: Option<ee_sim::geom::model_handle::ModelHandle>, t: &GeTransformation, scale: f32) -> bool {
    placed_visible(&ee_render::model_cache::PlacedModel { location: *t, model, scale, frame: 0 })
}

// ---------------------------------------------------------------------------------------------- the scene

/// EEInitialiseScene: the light and the time-of-day colour, the fade and letterbox, the scene's flags, the effect
/// queues, the render units' bars, once per scene, and the shared bitmap.
pub fn ee_gamecpp_ro_initialise_scene(camera: &ee_sim::world::camera_targets::CameraTargets) {
    if SCENE_INITIALISED.load(Relaxed) {
        return;
    }
    super::gfxops_direct::light_set_attenuation(0, 1.0);
    super::gfxops_direct::light_set_attenuation(1, 0.0);
    with_env(SceneEnvironment::reset_scene);
    super::gfxops_direct::light_set_style(1);
    super::gfxops_direct::light_set_attenuation(2, 0.0);
    effect_queues_clear(false);
    super::globals::set!(gB529066, false);
    camera.set_following(false);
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
    unload_render_objects();
    unload_render_units();
    clear_lists();
    set_unit_count(0);
    set_object_count(0);
    unload_ghost_records();
    super::world_read_lock(false);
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
    with_env(|e| scene::start_letterbox(&mut e.fade, out, frames, zoom))
}

/// TEST ONLY (the renderer's reference scenes, fixture/scene.rs): the frame clocks restarted at time `now` (the
/// graphics thread's frozen clock): the grid, water, ripple, cloud and sway clocks at 0 and the last frame times at `now`,
/// so the frames show the same phases whatever the run's history.
pub fn restart_frame_clocks(now: u32) {
    *SCENE_LAST.lock().unwrap() = Some(now);
    *TERRAIN_LAST.lock().unwrap() = Some(now);
    with_env(|e| {
        e.env.water_phase = 0.0;
        e.env.cloud_offset = 0.0;
    });
    super::globals::set!(gU4E9330, 0.0);
    ee_render::renderer::terrain_state::TerrainRender::restart_water_animation();
    super::rast::scene(|s| s.restart_water_time());
    // the trees' sway: its clock at 0, its last step now (it steps every period of the frozen clock: never)
    SWAY_CLOCK.store(0, Relaxed);
    SWAY_LAST.store(now, Relaxed);
}

/// EERenderObject::Fn10C036: the grid, water and cloud clocks, the light fade, the letterbox and the view zoom (the
/// bars cleared, the view band set, the UI's backgrounds shown or hidden), the camera and viewport, and the light
/// colours on a time-of-day change; once per frame (gB529066).
pub fn ee_gamecpp_ro_fn10c036(camera: &ee_sim::world::camera_targets::CameraTargets) {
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
    let (grid_next, step) = with_env(|e| {
        e.env.wind_speed = wind;
        let mut clocks =
            EeGfxSceneClocks { grid_phase: grid, water_phase: e.env.water_phase, cloud_offset: e.env.cloud_offset };
        scene::step_clocks(&mut clocks, elapsed, e.env.wind_speed);
        e.env.water_phase = clocks.water_phase;
        e.env.cloud_offset = clocks.cloud_offset;
        (clocks.grid_phase, scene::step(&mut e.fade, elapsed, zoom))
    });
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
        super::startup::set_game_view(camera, view);
        clear(0.0, bars.top_bar_end + 1.0);
        clear(bars.bottom_bar_start, height);
        if step.show_backgrounds {
            super::gfxops_direct::show_all_backgrounds(true);
            crate::frame::request_redraw();
        }
        if step.hide_backgrounds {
            super::gfxops_direct::show_all_backgrounds(false);
            crate::frame::request_redraw();
        }
    }
    super::globals::set!(gF4BE374, step.zoom);
    let (game, r) = (game_viewport(), rast());
    ee_ge_viewport_set_camera(super::records::ref_mut(game), &super::records::g_rts().mTransformation);
    super::rast::publish_projection(camera, super::records::ref_of(game));
    r.set_viewport(super::records::ref_of(game));
    super::rast::scene_viewport(super::records::ref_of(game));
    camera.frame.publish(*super::records::ref_of(game));
    let direction = camera_direction();
    let wind = super::records::g_fields().mWindDirection;
    let wind_direction = [wind.x, wind.y, wind.z];
    let changed = with_env(|e| {
        e.env.camera_yaw = um::um_arctan2(-direction.x, direction.y);
        e.env.direction = wind_direction;
        e.env.sea_level = 0.0;
        e.env.b8c = false;
        e.env.time_of_day != time_of_day
    });
    if changed {
        let (ambient, sun, moon) = (
            with_env(|e| e.ambient),
            super::records::world(world()).mSunDirection,
            super::records::world(world()).mMoonDirection,
        );
        // the blend of the 17 key frames, the lit direction and the prelit colour: ee_gfx scene.rs
        let mut tables = scene::initial_tables();
        tables.ambient_color = color(ambient);
        tables.sun = sun;
        tables.moon = moon;
        let light = scene::daylight(&tables, time_of_day);
        with_env(|e| {
            e.sun = light.direction;
            e.env.time_of_day = time_of_day;
            e.env.time_of_day_changed = true;
            let blend = rgb(light.light);
            let prelit = rgb(light.prelit);
            e.env.terrain_light_color = blend;
            e.env.unit_light_color = blend;
            e.env.terrain_ambient_color = ambient;
            e.env.unit_ambient_color = ambient;
            e.env.terrain_light_intensity = light.light_intensity;
            e.env.unit_light_intensity = light.light_intensity;
            e.env.terrain_ambient_intensity = light.ambient_intensity;
            e.env.unit_ambient_intensity = light.unit_ambient_intensity;
            e.env.prelit_color = prelit;
            e.env.dim_prelit_color = rgb(light.dim_prelit);
            e.env.color54 = prelit;
        });
    } else {
        with_env(|e| e.env.time_of_day_changed = false);
    }
    if (changed || step.fade_changed) && camera.following() {
        apply_lighting(EeGfxLighting::Terrain);
        let lights = super::rast::light_terrain(world_render_terrain());
        super::ro_views::te_terrain_lights(lights);
    }
    let hidden = super::global_objects::with_pref(|p| p.mL5BC);
    with_env(|e| e.env.show_hidden_units = hidden);
    super::globals::set!(gB529066, true);
}

/// EERenderObject::Fn10E8D1: the terrain pass's set-up: the frame's scene state, the space-cliff textures, the
/// visible terrain and its lighting, then the camera transform (at most every 100 ms while the camera follows).
pub fn ee_gamecpp_ro_fn10e8d1(camera: &ee_sim::world::camera_targets::CameraTargets) {
    let last = {
        let mut s = TERRAIN_LAST.lock().unwrap();
        *s.get_or_insert_with(now)
    };
    let viewport = game_viewport();
    let now = now();
    let elapsed = now.wrapping_sub(last);
    if !camera.following() {
        ee_gamecpp_ro_fn10c036(camera);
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
            render.set_space_cliff_textures(&CLIFF_TEXTURES.lock().unwrap());
        }
        render.update_visible_terrain(world_terrain(), super::records::ref_of(viewport), orthographic());
        apply_lighting(EeGfxLighting::Terrain);
        let lights = super::rast::light_terrain(world_render_terrain());
        super::ro_views::te_terrain_lights(lights);
    }
    if !camera.following() || elapsed >= 100 {
        let following = camera.following();
        let ripple = super::rast::transform_to_camera(world_render_terrain(), elapsed as f32 / 1000.0, following);
        super::ro_views::te_terrain_ripple(ripple);
        *TERRAIN_LAST.lock().unwrap() = Some(now);
    }
    camera.set_following(true);
}

/// LoadCliffTextures: the space-cliff and cliff-edge textures loaded into gU4E8EF0 (16 bits with alpha and MIP
/// levels, modulated; the renderer's: R4.5b step 5 part 2).
fn load_cliff_textures() {
    let load = EeGfxTextureLoad {
        pixel_depth: 16,
        mip_levels_to_drop: 0,
        frame_format: 0,
        volatility: 1,
        use_pack: true,
        has_alpha: true,
        mip_maps: true,
        alpha_mode: RO_STAGE_MODULATE as u32,
        color_mode: RO_STAGE_MODULATE as u32,
        min_filter: 0,
        mag_filter: 0,
        mip_filter: 1,
        mip_bias: 0.0,
        addressing: 0,
    };
    let mut textures = CLIFF_TEXTURES.lock().unwrap();
    for name in RO_CLIFF_TEXTURES {
        textures.push(super::ro_models::load_animated(&name.to_string_lossy(), &load));
    }
}

/// EERenderObject::QueueEffects: the effect render queues rebuilt over the visible tile rows (ee_gfx effect_obj.rs).
pub fn ee_gamecpp_ro_queue_effects(session: &ee_sim::world::game_hooks::SharedWorld) {
    // Release the mesh before replacing the queues, which can reenter rendering.
    let rows = world_render_terrain().visible_rows().to_vec();
    exec_ro(RoCmd::EffectQueuesFill(session, &rows));
}

// ---------------------------------------------------------------------------------------------- the lighting

/// The sky's lights for the wgpu sky pass: the light fade and the clouds' colour.
#[cfg(not(test))]
pub(crate) fn sky_lights() -> (f32, EeGfxColor) {
    with_env(|e| (e.fade.light_fade, color(e.env.color54)))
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
pub(super) fn lighting_inputs() -> EeGfxLightingInputs {
    with_env(|e| EeGfxLightingInputs {
        light_fade: e.fade.light_fade,
        fog_color: color(e.fog),
        orthographic: super::orthographic(),
        unit_lighting: super::global_objects::with_pref(|p| p.mUnitLighting),
        rear_clipping: rear_clipping(game_viewport()),
        zoom_lock: super::global_objects::with_pref(|p| p.mZoomLock),
        prelit: color(e.env.prelit_color),
        dim_prelit: color(e.env.dim_prelit_color),
        cloud: color(e.env.color54),
        terrain_ambient: color(e.env.terrain_ambient_color),
        terrain_light: color(e.env.terrain_light_color),
        unit_ambient: color(e.env.unit_ambient_color),
        unit_light: color(e.env.unit_light_color),
        terrain_ambient_intensity: e.env.terrain_ambient_intensity,
        terrain_light_intensity: e.env.terrain_light_intensity,
        unit_ambient_intensity: e.env.unit_ambient_intensity,
        unit_light_intensity: e.env.unit_light_intensity,
        sun: e.sun,
    })
}

/// The lighting set-up `kind` applied to the 3D scene's draw state and lights.
pub(super) fn apply_lighting(kind: EeGfxLighting) {
    use super::rast::scene;
    let ops = lighting(kind, &lighting_inputs());
    for op in ops.as_slice() {
        let (v, f) = (op.value, op.f);
        match op.kind {
            EeGfxRasterOpKind::Fog => scene(|s| s.fog_state = v),
            EeGfxRasterOpKind::FogColor => scene(|s| s.set_fog_color(f)),
            EeGfxRasterOpKind::FogRange => scene(|s| s.set_fog_range(f[0], f[1])),
            EeGfxRasterOpKind::FogType => scene(|s| s.fog.kind = v),
            EeGfxRasterOpKind::AmbientColor => scene(|s| s.set_ambient_color(f)),
            EeGfxRasterOpKind::AmbientIntensity => scene(|s| s.set_ambient_intensity(f[0])),
            EeGfxRasterOpKind::RemoveLights => {
                ee_render::gx::ffi::with_renderer(|r| r.scene_lights_mut().clear());
            }
            EeGfxRasterOpKind::Lighting => scene(|s| s.lighting = v),
            EeGfxRasterOpKind::LightColor => super::gfxops_direct::light_set_color([f[0], f[1], f[2]]),
            EeGfxRasterOpKind::LightIntensity => super::gfxops_direct::light_set_intensity(f[0]),
            EeGfxRasterOpKind::LightDirection => super::gfxops_direct::light_set_direction([f[0], f[1], f[2]]),
            EeGfxRasterOpKind::AddLight => super::gfxops_direct::rast_light(false),
            EeGfxRasterOpKind::UpdateLight => super::gfxops_direct::rast_light(true),
        };
    }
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
        if let Some(cls) = self.0.unit_classes().by_handle(class) {
            let f = &cls.fields;
            ee_sim::units::uck_dispatch::project_ground(
                f.mCategory,
                f.mUnitType,
                f.mCruiseAltitude,
                &mut point,
                |x, y| self.mesh_z(x, y),
            );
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
        object.with_parts(&self.0.shared.graphics, |parts| {
            ru.turret_angles.resize(parts.turrets.len(), 0.0);
            ru.turret_models.resize(parts.turrets.len(), None);
            for (i, part) in parts.turrets.iter().enumerate() {
                ru.turret_angles[i] = cx.mTurretAngles[i];
                ru.turret_models[i] = part.mModel;
            }
        });
        let orbitals = cx.mOrbitals.len();
        ru.orbital_angles.resize(orbitals, 0.0);
        ru.orbital_models.resize(orbitals, None);
        for (i, o) in cx.mOrbitals.iter().enumerate() {
            ru.orbital_angles[i] = o.angle;
            ru.orbital_models[i] = o.model;
        }
        let wheels = cx.mWheels.len();
        ru.wheel_angles.resize(wheels, 0.0);
        ru.wheel_models.resize(wheels, None);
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
        let stats = ee_sim::ids::StatsHandle::opt_u64(self.unit_rec(unit).unit.mStats);
        // the held World's upgrade (no second World access from inside the fill)
        let name = self.0.upgrade(stats).map_or(&[][..], |u| u.name().bytes());
        list_unit(out).set_name(name);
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
            p.civilization.mName.bytes_vec()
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
            let effect = item.raw();
            let records = &self.0.shared.areas;
            let template = crate::screens::civ_direct::ae_template(records, effect);
            let kind = crate::screens::area_effect_obj::tfields(records, template).mKind;
            if RO_AE_MORALE.contains(&(kind as i64)) {
                morale.found = true;
                morale.strength =
                    crate::screens::area_effect_ffi::ee_screens_ae_strength(records, effect) as i32 as u32;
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
fn fill_frame(camera: &ee_sim::world::camera_targets::CameraTargets, info: &FrameInfo) -> EeGfxFillFrame {
    let (picked, picked_count) = with_pools(|p| (p.picked.as_ptr(), p.picked.len()));
    let sea_level = with_env(|e| e.env.sea_level);
    EeGfxFillFrame {
        yaw: info.yaw,
        free_camera: camera.free(),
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
fn unit_opacity(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    candidate: &DrawnUnit,
    opacity: &mut f32,
) -> bool {
    let show_hidden = with_env(|e| e.env.show_hidden_units);
    super::ro_units::unit_opacity(owner, camera, candidate.unit, candidate.scale, show_hidden, opacity)
}

/// A render map's insert: the units' (`objects` false) or the map objects' map `k` (0..2) by texture.
fn insert(objects: bool, k: i64, texture: Option<ee_render::renderer::textures::AnimatedTextureId>, item: P) {
    super::ro_lists::insert(objects, k, texture, item);
}

/// Fill one live entry. Ambient counting and the primary model load precede
/// the world read for both pools. Each pool has its own drawing and picker order.
fn fill_live(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    candidate: &DrawnUnit,
    info: &mut FrameInfo,
) {
    enum Filled {
        Tree { selected: bool, transformation: GeTransformation },
        Unit { fighting: f32, circle_draw: Option<(GeTransformation, P)>, is_foundation: bool },
    }
    let unit = candidate.unit;
    let complex = candidate.complex;
    let (pool_index, out, map) = if candidate.tree {
        let index = object_count();
        let out = object_at(index as usize) as P;
        (index, out, i64::from(unit_opacity(owner, camera, candidate, &mut fill_object_at(out).opacity)))
    } else {
        let index = unit_count();
        let out = unit_at(index as usize) as P;
        (index, out, i64::from(unit_opacity(owner, camera, candidate, &mut list_unit_at(out).head.opacity)))
    };
    if info.ambient {
        if candidate.tree || complex == 0 {
            super::ambient_io::game_count_tree(unit);
        } else {
            super::ambient_io::game_count_unit(complex);
        }
    }
    let source = crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize;
    if candidate.tree {
        fill_object_at(out).object = source as u64;
    } else {
        list_unit_at(out).head.source = source as u64;
    }
    super::media_load(source, true);
    let frame = fill_frame(camera, info);
    let filled = read_unit_in(owner, UnitKey::Id(candidate.id), |sim_world, record| {
        let view = ee_sim::world::UnitView::from_world_id(sim_world, candidate.id)?;
        if candidate.tree {
            let mut transformation = GeTransformation::default();
            let selected = fill_object_fields(
                sim_world,
                view,
                fill_object_at(out),
                &frame,
                &mut transformation,
                &mut GameFill(sim_world),
            );
            return Some(Filled::Tree { selected, transformation });
        }
        let cls = view.class_in(sim_world).expect("a unit's class");
        let list_u = list_unit_at(out);
        list_u.inner_collision_sphere = cls.inner_collision_sphere();
        list_u.class_scale = cls.unit_class().fields.mScale;
        list_u.air = cls.domains() & 1 != 0;
        let head = core::ptr::from_mut(&mut list_u.head);
        let mut r = ee_render::gfx::fill::EeGfxFillUnitResult::default();
        exec_ro(RoCmd::FillUnitFields(sim_world, view, head, &frame, &mut r));
        // A normal complex unit is its own physical model. Keep the
        // original draw target for circles even if a callback changed links.
        let circle_draw = r.circle.then(|| {
            let owner = if complex == unit {
                record
            } else {
                sim_world.units().get_by_handle(complex as u64).expect("complex unit")
            };
            (owner.physical_model.location, ee_sim::ids::StatsHandle::opt_raw(record.unit.mStats))
        });
        let is_foundation = complex != 0
            && record.unit.mComplexUnit.is_some_and(|id| {
                if id == candidate.id {
                    record.complex.mIsFoundation
                } else {
                    sim_world.units().get(id).is_some_and(|u| u.complex.mIsFoundation)
                }
            });

        Some(Filled::Unit { fighting: r.fighting, circle_draw, is_foundation })
    })
    .expect("a live render candidate");
    match filled {
        Filled::Tree { selected, transformation } => {
            if selected {
                super::ro_lists::select_object(out);
            }
            let head = fill_object_at(out);
            let (index, opacity) = (head.model_index, head.opacity);
            insert(true, map, ee_render::gfx::effect_reads::Gobj(source).texture(index as usize), out);
            picker_add(owner, camera, unit, &transformation, opacity);
            insert(true, 2, ee_render::gfx::effect_reads::Gobj(source).shadow_texture(), out);
            set_object_count(pool_index + 1);
        }
        Filled::Unit { fighting, circle_draw, is_foundation } => {
            info.fighting += fighting;
            if let Some((location, stats)) = circle_draw {
                draw_ground_circle(&location, crate::gamecpp::records::stats(stats).mRange, 2);
            }
            let head = &list_unit_at(out).head;
            let (source2, opacity, animation, transformation) =
                (head.source2 as P, head.opacity, head.animation, head.transformation);
            if source2 != 0 {
                super::media_load(source2, true);
            }
            picker_add(owner, camera, unit, &transformation, opacity);
            insert(false, map, ee_render::gfx::effect_reads::Gobj(source).texture(animation as usize), out);
            if complex != 0 && !is_foundation {
                insert(false, 2, ee_render::gfx::effect_reads::Gobj(source).shadow_texture(), out);
            }
            set_unit_count(pool_index + 1);
        }
    }
}

/// GetTileHasTree: whether any unit on a tile is a map object (its class has mIsTree).
fn tile_has_tree(tile: P) -> bool {
    super::map::tile_units(tile).any(|unit| super::unit_class_of(unit).mIsTree)
}

/// EERenderObject::FillDoppelgangerObject: a render object for a remembered map object on a tile the current player
/// cannot see, when the pool has room and the model is in the view.
#[allow(clippy::too_many_arguments)]
fn fill_doppelganger_object(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    d: ee_sim::ids::DoppelgangerId,
    image: &dop::Image,
    out: P,
    x: i32,
    y: i32,
    info: &FrameInfo,
) {
    let unit = image.object.base.mUnit.raw();
    let class = image.class.expect("live image class");
    let scale = class.scale;
    let id = super::unit_id(unit) as i32;
    let size = class.tile_size;
    let place = capture::object_place(id, size, x as i32, y as i32);
    let z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[place.0, place.1]) as f32;
    let t = placed(info.yaw, place.0, place.1, z);
    let model = ee_render::gfx::effect_reads::Gobj(image.model).model(image.animation() as usize);
    if object_count() >= RO_OBJECT_POOL || !model_in_view(model, &t, scale) {
        return;
    }
    let maximum = image.maximum.expect("live image upgrade");
    let hit_points = image.object.hit_points();
    let object = image.model;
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
    let (shadow_scale, f1c) = if shadowed { (class.shadow, class.ff4) } else { (0.0, 0.0) };
    let image = dop::image(owner, d);
    let index = image.animation() as u32;
    let frame = image.frame();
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
    picker_add(owner, camera, unit, &t, 1.0);
    insert(true, 2, ee_render::gfx::effect_reads::Gobj(object).shadow_texture(), out);
    set_object_count(object_count() + 1);
}

/// EERenderObject::FillDoppelgangerUnit: a render unit for a remembered unit on a tile the current player cannot
/// see, when the pool has room and the model is in the view: the remembered location (or the tile's centre on the
/// ground), the class's orientation flag and the model; the render unit's fields, the ground height (0 over water) and
/// the build progress scale.
#[allow(clippy::too_many_arguments)]
fn fill_doppelganger_unit(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    d: ee_sim::ids::DoppelgangerId,
    image: &dop::Image,
    out: P,
    map: i64,
    x: i32,
    y: i32,
    info: &FrameInfo,
) {
    let unit = image.object.base.mUnit.raw();
    let class = image.class.expect("live image class");
    let scale = image.object.complex_fields().map_or(class.scale, |c| c.mScale);
    let mut t;
    if let Some(c) = image.object.complex_fields() {
        t = c.mTransformation;
    } else {
        t = GeTransformation::IDENTITY;
        let size = class.tile_size as f32;
        let px = size * 0.5 + x as f32;
        let py = size * 0.5 + y as f32;
        let pz = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[px, py]) as f32;
        set_position(&mut t, px, py, pz);
    }
    if class.faces_camera {
        t.set_orientation(RotationOrder::Ypr, info.yaw, 0.0, 0.0);
    }
    if class.faces_camera {
        t.set_orientation(RotationOrder::Ypr, info.yaw, 0.0, 0.0);
    }
    let model = ee_render::gfx::effect_reads::Gobj(image.model).model(image.animation() as usize);
    if unit_count() >= RO_UNIT_POOL || !model_in_view(model, &t, scale) {
        return;
    }
    let foundation = image.object.complex_fields().is_some_and(|c| c.mIsFoundation);
    let shadow_scale = if !foundation { class.shadow } else { 0.0 };
    let ff4 = class.ff4;
    {
        let u = list_unit_at(out);
        u.head.info = class.handle as u64;
        u.head.category = class.category as i32;
        u.head.unit_class_index = class.kind;
        u.head.l118 = class.family as i32;
        u.head.shadow_scale = shadow_scale;
        u.head.ff4 = ff4;
        u.inner_collision_sphere = class.collision;
        u.class_scale = class.scale;
        u.air = class.air;
        u.set_name(&[]);
    }
    let player_color = player_color(image.owner);
    let source = image.model;
    {
        let head = &mut list_unit_at(out).head;
        head.source2 = 0;
        head.player_color = player_color;
        head.area_effect_strength = 0;
        head.scale = scale;
        head.opacity = 1.0;
        head.is_tinted = false;
        head.has_sub_model_offset = false;
        head.grid_size = class.tile_size;
        head.is_fogged = true;
        head.source = source as u64;
    }
    if !image.object.is_built() && image.object.hit_points() > 1 {
        let player_id = list_unit_at(out).head.player_id;
        let source2 = scaffolding_model(class.handle, player_id as usize);
        list_unit_at(out).head.source2 = source2 as u64;
        if source2 != 0 {
            super::media_load(source2, true);
        }
    }
    super::media_load(source, true);
    let water = super::rast::world_terrain().is_water_tile(um::floor(t.x()) as u32, um::floor(t.y()) as u32);
    let ground = if water && t.z() >= 0.0 { 0.0 } else { ground_z([t.x(), t.y(), t.z()]) };
    let image = dop::image(owner, d);
    if !image.object.is_built() && image.object.hit_points() != 1 {
        let maximum = image.maximum.expect("live image upgrade");
        let hit_points = image.object.hit_points();
        t.scale(1.0, 1.0, hit_points as f32 / maximum as f32);
    }
    let frame = image.frame();
    let animation = image.animation();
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
    picker_add(owner, camera, unit, &t, 1.0);
    insert(false, map, ee_render::gfx::effect_reads::Gobj(source).texture(0), out);
    insert(false, 2, ee_render::gfx::effect_reads::Gobj(source).shadow_texture(), out);
    set_unit_count(unit_count() + 1);
}

/// EERenderObject::FillGhostRecords: a render record for every ghost unit, when the ghost units changed.
fn fill_ghost_records(owner: &crate::sim_world::WorldCell, session: &ee_sim::world::game_hooks::SharedWorld) {
    let mut record = EeGfxListGhost::default();
    let _guard = session.ghost_units.section.lock();
    for obj in ee_sim::app::ghosts::draw_records(owner, &session.ghost_units) {
        let g = &obj.fields;
        let class = obj.class.handle as P;
        let upgrade = super::records::player_upgrade(g.mPlayer.raw(), obj.class.kind as u32);
        let source = super::records::stats_links(upgrade).mModel.raw();
        record.unit.head.source = source as u64;
        super::media_load(source, true);
        let player_color = player_color(g.mPlayer.raw());
        let mut t = obj.transformation;
        t.m[2][3] += 0.001;
        let unit_type = super::records::uc(class).mUnitType as i32 as i64;
        if unit_type == RO_TYPE_SPACE_TURRET {
            t.m[2][3] += super::globals::get!(gSpaceTurretHeight);
        } else if unit_type == RO_TYPE_ORBITAL_STATION {
            t.m[2][3] += super::globals::get!(gSpaceStationHeight);
        }
        let frame = (g.mFrame as i64) as u32;
        record.unit.head.fraction = 0.0;
        record.unit.head.current_frame = frame;
        record.unit.head.next_frame = frame;
        record.unit.head.animation = (g.mAnimation as i64) as i32;
        record.unit.head.source2 = 0;
        record.unit.head.is_fogged = false;
        record.unit.head.scale = super::records::stats(upgrade).mScale;
        record.unit.head.can_place = (g.mCanPlace as i64) != 0;
        let uc = crate::gamecpp::records::uc(class);
        record.unit.head.grid_size = (uc.mTileSize as i64) as i32;
        record.unit.head.player_color = player_color;
        record.unit.head.info = class as u64;
        record.unit.head.category = (uc.mCategory as i64) as i32;
        record.unit.head.is_tinted = false;
        record.unit.head.has_sub_model_offset = false;
        record.unit.head.transformation = t;
        record.unit.inner_collision_sphere = uc.mInnerCollisionSphere;
        record.unit.class_scale = uc.mScale;
        record.unit.air = (uc.mDomains & 1) != 0;
        record.land_building = uc.mIsLandBuildingClass;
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

/// A candidate owns the small model snapshot needed by the viewport. Neither
/// the renderer nor the picker's callbacks need a borrowed simulation unit.
struct DrawnAsk<'a> {
    unit: P,
    scale: f32,
    drawn: &'a mut BTreeSet<P>,
    physical: Option<(ee_render::model_cache::PlacedModel, Option<ee_sim::world::unit::ModelVolumes>)>,
}

impl DrawnHost for DrawnAsk<'_> {
    fn first_drawn(&mut self) -> bool {
        self.drawn.insert(self.unit)
    }

    fn complex_in_view(&mut self) -> bool {
        let (placed, volumes) = self.physical.as_ref().expect("complex unit");
        match volumes {
            Some(volumes) => {
                let viewport = super::rast::game_viewport();
                let cmd = RoCmd::VolumesVisible(&placed.location, placed.scale, volumes, viewport, orthographic());
                exec_ro(cmd) != 0
            }
            None => placed_visible(placed),
        }
    }

    fn model_in_view(&mut self, x: f32, y: f32) -> bool {
        let z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32;
        let t = placed(camera_yaw(), x, y, z);
        let model = ee_render::gfx::effect_reads::Gobj(
            crate::gamecpp::gameops_direct::un_get_model(self.unit, &[], &[]) as usize,
        )
        .model(0);
        model_in_view(model, &t, self.scale)
    }
}

/// Follow each link only after the previous part's visibility and fill calls.
#[derive(Clone, Copy)]
enum Part {
    Outer(P),
    After(UnitId),
}

impl Part {
    fn anchor(self) -> UnitKey {
        match self {
            Self::Outer(unit) => UnitKey::Handle(unit),
            Self::After(id) => UnitKey::Id(id),
        }
    }

    fn resolve<'a>(
        self,
        world: &'a ee_sim::World,
        anchor: &ee_sim::world::unit::Unit,
    ) -> Option<ee_sim::world::UnitView<'a>> {
        let units = world.units();
        let cx = anchor.unit.mComplexUnit;
        let id = match self {
            Self::Outer(_) => match cx {
                Some(complex) => super::records::outer_carrier(units, complex),
                None => units.id_of_handle(anchor.as_handle())?,
            },
            Self::After(_) => units.get(cx?)?.complex.mNextPart?,
        };
        ee_sim::world::UnitView::from_world_id(world, id)
    }
}

struct DrawnUnit {
    id: UnitId,
    unit: P,
    scale: f32,
    tree: bool,
    complex: P,
    visible: bool,
}

/// Resolve the next part, its draw facts and its physical model together.
/// A unit whose footprint spans several tiles counts once (`drawn`).
fn drawn_unit(
    owner: &crate::sim_world::WorldCell,
    part: Part,
    tile: P,
    drawn: &mut BTreeSet<P>,
    player: P,
    free_camera: bool,
) -> Option<DrawnUnit> {
    let (units, objects) = (unit_count(), object_count());
    let (id, unit, facts, complex, physical) = read_unit_in(owner, part.anchor(), |w, anchor| {
        let u = part.resolve(w, anchor)?;
        let t = ee_sim::world::TileView::from_world_handle(w, tile as u64).expect("a tile");
        let p = ee_sim::world::PlayerView::from_world_handle(w, player as u64).expect("a player");
        let facts = ee_render::gfx::fill::unit_drawn_facts(w, u, t, p, free_camera, units, objects);
        let complex = u.complex_unit_handle_in(w) as P;
        let physical = u.unit_fields().mComplexUnit.and_then(|id| w.units().get(id)).map(|c| {
            let pm = &c.physical_model;
            let placed = ee_render::model_cache::PlacedModel {
                location: pm.location,
                model: pm.model,
                scale: pm.scale,
                frame: pm.frame,
            };
            (placed, pm.built_volumes)
        });
        Some((u.unit_id()?, u.handle() as P, facts, complex, physical))
    })?;
    let mut ask = DrawnAsk { unit, drawn, scale: facts.scale, physical };
    let visible = ee_render::gfx::walk::unit_drawn(&facts, &mut ask) && !super::picker::contains(facts.id as u32);
    Some(DrawnUnit { id, unit, scale: facts.scale, tree: facts.is_tree, complex, visible })
}

/// EERenderObject::FillRenderLists: the frame's render lists: the pools reset, the units picked, the visible tiles
/// walked (units, map objects, remembered ones), the ghost units, then the music intensity and the ambient sounds.
pub fn ee_gamecpp_ro_fill_render_lists(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    let mut drawn: BTreeSet<P> = BTreeSet::new();
    let mut doppelgangers: BTreeSet<ee_sim::ids::DoppelgangerId> = BTreeSet::new();
    let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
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
    let camera = &session.camera;
    ee_gamecpp_ro_fn10e8d1(camera);
    unload_render_objects();
    unload_render_units();
    with_pools(|p| p.lines.clear());
    clear_lists();
    unload_ghost_records();
    with_pools(|p| p.label_unit = 0);
    let free_camera = camera.free();
    // the units in a drawn selection box (the main game's, else the editor's or its trigger tab's)
    let pick = |rectangle: &ee_base::math::types::GeRectangle, player: P| {
        let ids = super::picker::pick_ids(rectangle, player == 0, player as *mut c_void, 0);
        with_pools(|p| p.picked = ids);
    };
    if !free_camera {
        if let Some(rect) = crate::iced_ui::hud_model::world_selection().outline() {
            pick(&rect, player);
        } else {
            with_pools(|p| p.picked.clear());
        }
    } else {
        #[cfg(not(test))]
        let editor = crate::screens::editor_form_ffi::editor_selection_box();
        #[cfg(test)]
        let editor = None::<ee_base::math::types::GeRectangle>;
        if let Some(rect) = editor {
            pick(&rect, 0);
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
        super::picker::pick_default_at([at.x, at.y], 1, false)
    } else {
        0
    };
    if info.picked_unit != 0 && super::records::with_unit_in(owner, info.picked_unit, |u| u.unit.mHitPoints) <= 0 {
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
            for first in super::map::tile_units(tile) {
                let mut part = Part::Outer(first);
                while let Some(candidate) = drawn_unit(owner, part, tile, &mut drawn, player, free_camera) {
                    part = Part::After(candidate.id);
                    if candidate.visible {
                        if !candidate.tree && candidate.complex != 0 {
                            count += 1.0;
                        }
                        fill_live(owner, camera, &candidate, &mut info);
                    }
                }
            }
            if !super::map::tile_seen_by(tile, player) && !free_camera {
                for d in super::map::tile_doppelgangers(tile) {
                    let image = dop::image(owner, d);
                    if image.object.base.mPlayer.raw() != player || (image.live_foundation && image.owner != player) {
                        continue;
                    }
                    let class = image.class.expect("live remembered unit");
                    let (large, tree, obstacle) = (class.tile_size > 1, class.tree, class.obstacle);
                    if large && !doppelgangers.insert(d) {
                        continue;
                    }
                    if !tree {
                        let out = unit_at(unit_count() as usize) as P;
                        let map = i64::from(obstacle);
                        fill_doppelganger_unit(owner, camera, d, &image, out, map, x, y, &info);
                    } else {
                        let out = object_at(object_count() as usize) as P;
                        fill_doppelganger_object(owner, camera, d, &image, out, x, y, &info);
                    }
                }
            }
        }
    }
    super::picker::lock_default(false);
    fill_ghost_records(owner, session);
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
            live == 0 || super::records::with_unit_in(owner, live, |u| u.unit.mHitPoints == 1)
        };
        list_unit_at(out).head.second_full_opacity = second;
    }
    // RFIL (TEST ONLY)
    super::ro_views::rc_fill(owner, camera, &info, SWAY_CLOCK.load(Relaxed), count);
    super::globals::set!(gB529068, true);
    let music_due = {
        let last = *MUSIC_LAST.lock().unwrap();
        music_follows_battle() && time.wrapping_sub(last) >= RO_MUSIC_PERIOD
    };
    if music_due {
        *MUSIC_LAST.lock().unwrap() = time;
        let current = super::music_io::current_intensity();
        super::music_io::request_intensity(ee_render::gfx::walk::music_intensity(current, info.fighting, count));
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
pub(super) fn world_key(world: &ee_sim::World, player: u64, group: u64) -> u64 {
    let mut key = Fnv::new();
    let player = world.player_by_handle(player).expect("published RFIL player");
    let selected = world.groups().get_raw(group).map_or(&[][..], |g| g.units.as_slice());
    let id = |handle: usize| {
        if handle == 0 {
            0
        } else {
            world.units().get_by_handle(handle as u64).expect("live viewed unit").rts.mUnitID
        }
    };
    key.add(player.raw_id());
    key.add(id(player.objects.mViewedUnit.raw()));
    key.add(id(player.objects.mSelectedViewedUnit.raw()));
    let header = ee_sim::world::WorldView::from_world(world).expect("RFIL header");
    let map = world.map_by_handle(header.rts().get().mMap as u64).expect("published RFIL map");
    let terrain: &ee_render::renderer::terrain_state::TerrainRender = map.render.get().expect("map terrain");
    for &[y, first, last] in terrain.visible_rows() {
        for x in first..=last {
            let tile = map.tile(i64::from(x as u32), i64::from(y as u32));
            key.add(x as u32);
            key.add(y as u32);
            let visibility = tile.map_or(0, |tile| tile.visibility(player.raw_id() as usize));
            let visible = player.rts.mSeesAll || visibility > 0;
            let seen = player.rts.mSeesAll || visibility > 1;
            key.add(visible as u32 | (seen as u32) << 1);
            key.add(tile.map_or(0, |tile| tile.doppelgangers().len() as u32));
            let Some(tile) = tile else { continue };
            for &handle in tile.units() {
                let Some(unit) = world.units().get_by_handle(handle) else { continue };
                key.add(unit.rts.mUnitID);
                key.add(unit.unit.mHitPoints as u32);
                key.add(unit.unit.mResourceAmount as u32);
                let Some(cx) = unit.unit.mComplexUnit.and_then(|id| world.units().get(id)) else { continue };
                for row in cx.physical_model.location.m {
                    for v in row {
                        key.bytes(&v.to_le_bytes());
                    }
                }
                key.add(cx.physical_model.frame);
                key.add(cx.complex.mNextFrame as u32);
                key.bytes(&cx.complex.mAnimationFraction.to_le_bytes());
                key.add(cx.complex.mAnimation);
                key.add(ee_sim::units::script::command_kind(world, cx.complex.mCommand));
                let member = selected.contains(&cx.as_handle());
                key.add(cx.complex.mIsBuilt as u32 | (member as u32) << 1);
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
    with_env(|e| scene::start_fade(&mut e.fade, down, frames))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn multipart_walk_starts_at_the_carrier_and_checks_each_link_generation() {
        use ee_sim::world::unit::Unit;
        let mut world = ee_sim::World::new();
        let units = world.units_mut();
        let (carrier, _) = units.insert(Box::new(Unit::new(true)), false);
        let (part, p) = units.insert(Box::new(Unit::new(true)), false);
        let cx = units.get_mut(carrier).unwrap();
        cx.unit.mComplexUnit = Some(carrier);
        cx.complex.mNextPart = Some(part);
        let tail = units.get_mut(part).unwrap();
        tail.unit.mComplexUnit = Some(part);
        tail.complex.mPreviousPart = Some(carrier);
        let resolve = |world: &ee_sim::World, step: Part| step.resolve(world, step.anchor().resolve(world)?)?.unit_id();
        assert_eq!(resolve(&world, Part::Outer(p as P)), Some(carrier));
        assert_eq!(resolve(&world, Part::After(carrier)), Some(part));
        assert_eq!(resolve(&world, Part::After(part)), None);
        world.units_mut().remove(part).unwrap();
        let (replacement, _) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        assert_ne!(replacement, part);
        assert_eq!(resolve(&world, Part::After(carrier)), None);
        assert_eq!(resolve(&world, Part::After(part)), None);
        let (simple, handle) = world.units_mut().insert(Box::new(Unit::new(false)), false);
        assert_eq!(resolve(&world, Part::Outer(handle as P)), Some(simple));
        assert_eq!(resolve(&world, Part::After(simple)), None);
    }

    #[test]
    fn resetting_scene_restarts_lighting_but_preserves_the_bar_clear_flag() {
        let mut state = SceneEnvironment::default();
        assert_eq!(state.ambient, RO_WHITE);
        assert_eq!(state.fog, RO_WHITE);
        scene::start_fade(&mut state.fade, true, 4);
        scene::step(&mut state.fade, 2.0, 1.0);
        assert_eq!(state.fade.light_fade, 0.5);
        state.fade.bars_cleared = true;
        state.reset_scene();
        assert!(state.fade.bars_cleared);
        assert_eq!(state.fade.light_fade, 1.0);
        assert_eq!(state.ambient, [0.663, 0.784, 1.0]);
        assert_eq!(state.env.time_of_day, -100.0);
    }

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
    fn the_frame_info_mirrors_the_cpp() {
        assert_eq!(offset_of!(FrameInfo, yaw), size_of::<usize>());
        assert_eq!(offset_of!(FrameInfo, frame), size_of::<usize>() + 8);
        assert_eq!(offset_of!(FrameInfo, ambient), size_of::<usize>() + 8 + size_of::<u32>());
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
