//! The weather (game core lane, round 10, lane D; was EEEMStorm.cpp's and EEEnvironmentManager.cpp's bodies): a
//! storm's start (its goal in a random player's town, its start over water or cliffs and hills, the shaped path and
//! the weather effect around it), its route request, its save and load, its step's host (ee_sim app storm.rs's
//! [`StormHost`] over one-statement cases), the environment manager's storms, wind and save, and the TEST ONLY storm
//! record (STRM) and sweep. Each C++ call is a one-statement case of Empire Earth.cpp's `EECore10OpD2`
//! ([`super::EeGameCpp`]'s `Ds` ops). A storm is Rust's [`Storm`] (was the C++ class EEEMStorm; game core round 25),
//! and the simulation owns the ordered storm lists and shared bounds.
//!
//! Simulation code (RUST_PLAN 2.1): the random draws are the C++'s, in its order (the player, the town, the snow's
//! coin, the steps; the storm roll and its extra draw); the wind's step is the same f32 sum and its rate the C++'s
//! double division rounded to f32; `UMFloatToLong` is `lrintf`.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::sync::Arc;

use ee_base::math::um;
use ee_sim::app::storm::{self as st, EeAppStormFields, StormHost};
use ee_sim::app::{capture::Recording, capture_record::Payload};
use ee_sim::astar::modifier_obj::{handle, new_storm_planner, new_storm_shaper};
use ee_sim::astar::request::{dereference, is_done, path_tiles};
use ee_sim::records::EeEnvironmentFields;
use ee_sim::world::environment::{Environment, StormArea, StormRect};

use ee_sim::units::player_lists::{player_op, ListOp, PlayerList};

use super::persistent::Pf;
use super::P;
use ee_render::gfx::effect_obj::EeGfxEffectHead;
use ee_render::gfx::effect_state::EeGfxEffectRecord;

/// `kStormUnknown`, `kStormRain`, `kStormSnow`, `kStormHurricane`, `kStormBlizzard`.
const STORM_UNKNOWN: i32 = 0;
const STORM_RAIN: i32 = 1;
const STORM_SNOW: i32 = 2;
const STORM_HURRICANE: i32 = 3;
const STORM_BLIZZARD: i32 = 4;
/// `kGraphicEffectRain`, `kGraphicEffectSnow`.
const EFFECT_RAIN: i64 = 0x54;
const EFFECT_SNOW: i64 = 0xac;
/// the wind's limits (EEEnvironmentManager.cpp's .rdata)
const WIND_STEP_MAXIMUM: f32 = 1.3333333e-06;
const WIND_MINIMUM: f32 = 1.25e-06;
const WIND_MAXIMUM: f32 = 1.4285714e-06;
const WIND_STEP_MINIMUM: f32 = 1e-08;

// ---- the storm

/// A storm of the environment manager (was the C++ class EEEMStorm, sizeof 0x74: its name, which nothing read, went
/// with it). Made by [`new_storm`], freed by [`delete_storm`]; `P` is its address.
#[derive(Default)]
pub struct Storm {
    /// the step's members (ee_sim app storm.rs)
    fields: EeAppStormFields,
    /// the route, last tile first (`mPath`)
    path: Vec<[i32; 2]>,
    /// the effect's tiles' bounds (`IsInStorm`'s)
    area: StormArea,
    start: [i32; 2],
    goal: [i32; 2],
    /// Live, referenced weather effect. Only assigned after a successful lookup.
    effect: P,
    /// The save's numeric ID owns no effect and may be dropped without repair.
    pending_effect: u32,
    /// the route request (referenced)
    request: P,
    /// its environment manager
    manager: P,
}

fn sm<'a>(s: P) -> &'a mut Storm {
    super::records::at_head_mut(s, 0)
}

fn fields<'a>(s: P) -> &'a mut EeAppStormFields {
    &mut sm(s).fields
}

fn effect<'a>(s: P) -> &'a mut P {
    &mut sm(s).effect
}

fn request<'a>(s: P) -> &'a mut P {
    &mut sm(s).request
}

fn effect_head_record<'a>(eff: P) -> &'a mut EeGfxEffectRecord {
    let p = super::records::at_head_mut::<EeGfxEffectHead>(eff, 0).record as P;
    super::records::at_head_mut(p, 0)
}

/// `effect->GetCenterPoint()`: the storm effect's centre tile (its record's)
fn storm_center(effect: P) -> [i32; 2] {
    let s = &effect_head_record(effect).storm;
    [s.center_x as i32, s.center_y as i32]
}

fn area(s: P) -> StormRect {
    sm(s).area.bounds()
}

/// The storm's effect's record (its head's first member).
fn effect_record<'a>(s: P) -> &'a mut EeGfxEffectRecord {
    effect_head_record(*effect(s))
}

/// `new EEEMStorm(kind, manager)`.
fn new_storm(storm_type: i32, manager: P) -> P {
    let s = Box::into_raw(Box::new(Storm { manager, ..Storm::default() })) as P;
    *fields(s) = st::new_fields(storm_type);
    *effect(s) = 0;
    *request(s) = 0;
    s
}

/// `delete storm` (its destructor released it).
fn delete_storm(s: P) {
    storm_release(s);
    // SAFETY: made by new_storm, not used after
    drop(super::take_boxed::<Storm>(s));
}

fn is_rain(storm_type: i32) -> bool {
    storm_type == STORM_RAIN || storm_type == STORM_HURRICANE
}

fn is_snow(storm_type: i32) -> bool {
    storm_type == STORM_SNOW || storm_type == STORM_BLIZZARD
}

fn largest_continent(continent_type: i32) -> P {
    let cm = super::records::at_head_mut::<ee_sim::astar::cm::EeAStarCmRecord>(
        super::global_objects::gContinentManager.as_mut_ptr() as P,
        0,
    );
    let idx = cm.largest_continent(continent_type) as u16 as usize;
    cm.table(ee_sim::astar::cm::EeAStarCmTable::Continents)[idx] as P
}

fn random_terrain_area(env: &Environment, hill: bool) -> P {
    let cm = super::records::at_head_mut::<ee_sim::astar::cm::EeAStarCmRecord>(
        super::global_objects::gContinentManager.as_mut_ptr() as P,
        0,
    );
    if hill {
        cm.random_area(7, 0, &env.random) as P
    } else {
        cm.random_continent(3, &env.random) as P
    }
}

fn effect_reference(eff: P) {
    ee_render::gfx::effect_obj::ee_gfx_effect_reference(eff as *mut EeGfxEffectHead);
}

fn effect_release(eff: P) {
    // SAFETY: the storm holds a reference to this live effect until release.
    unsafe { ee_render::gfx::effect_obj::ee_gfx_effect_release(eff as *mut EeGfxEffectHead) }
}

fn effect_tile_count(eff: P) -> u32 {
    ee_render::gfx::ffi_effect::ee_gfx_storm_tile_count(effect_head_record(eff))
}

fn point_io(pt: &mut [i32; 2], file: Pf, save: bool) -> i64 {
    i64::from(ee_base::math::u2d::point_io_long(&mut file.f(), pt, save))
}

fn rect_io(rect: &mut StormRect, file: Pf, save: bool) {
    let mut fields = [rect.bottom, rect.left, rect.right, rect.top];
    ee_base::math::u2d::rect_io_long(&mut file.f(), file.is_open(), &mut fields, save);
    if !save {
        // A short read still updates the fields read before the error.
        [rect.bottom, rect.left, rect.right, rect.top] = fields;
    }
}

/// `Begin`: the goal in a random player's town (else the largest land, else any continent), the start over the
/// largest water (rain), a random cliff or hill (snow) or any continent, the path shaped around the start, the weather
/// effect over the tiles it visited, the route request; state 2.
fn storm_begin(world: &dyn ee_sim::world::game_hooks::GameWorld, env: &Environment, s: P) {
    let sample = |area: P| {
        let p = ee_sim::astar::cm_inline::sample_point(world, area as u64);
        [p.mX, p.mY]
    };
    let pl = super::app_direct::random_player(&env.random);
    let mut a: P = 0;
    let town = pl != 0 && player_op(pl as u64, PlayerList::Towns, ListOp::Len) != 0 && {
        a = super::app_direct::random_town(pl, &env.random);
        a != 0
    };
    if !town {
        a = largest_continent(1);
        if a == 0 {
            a = largest_continent(0);
        }
    }
    sm(s).goal = sample(a);
    let kind = fields(s).mType;
    a = 0;
    if is_rain(kind) {
        a = largest_continent(2);
    } else if is_snow(kind) {
        if env.random.generate() <= 0.5 {
            a = random_terrain_area(env, false);
        } else {
            a = random_terrain_area(env, true);
        }
    }
    if a == 0 {
        a = largest_continent(0);
    }
    sm(s).start = sample(a);
    let start = sm(s).start;
    let goal = sm(s).goal;
    let size = super::records::world_map_rts().mSize;
    let inner = StormRect::at(start).grown(4, size);
    let outer = inner.grown(4, size);
    let steps = env.random.generate_int(0x2d, 0x87);
    let shaper = new_storm_shaper(inner.astar(), outer.astar(), steps as i32, is_rain(kind), is_snow(kind));
    let bounds = StormRect::at(start).grown(30, size);
    let map = super::records::g_rts().mMap as usize as u64;
    let window = ee_sim::astar::pm_entry::EePathWindow {
        top: bounds.top,
        left: bounds.left,
        bottom: bounds.bottom,
        right: bounds.right,
    };
    let (_tiles, seen) = ee_sim::astar::pm_entry::find_path_visited(
        0,
        map,
        (start[0], start[1]),
        (goal[0], goal[1]),
        window,
        4,
        0x6e,
        handle(&shaper) as usize as u64,
        true,
    );
    let visited: Vec<[i32; 2]> = seen.iter().map(|t| [t.x, t.y]).collect();
    let graphic = if is_rain(kind) {
        env.graphic_effects().get(EFFECT_RAIN as u32)
    } else if is_snow(kind) {
        env.graphic_effects().get(EFFECT_SNOW as u32)
    } else {
        0
    };
    let mut eff_handle: u32 = 0;
    let eff_mgr = *super::records::at_head_mut::<*mut ee_render::gfx::ffi_manager::EeGfxEffectManager>(
        super::records::g_fields().mEffectManager as P,
        0,
    );
    super::fx_world::ee_gamecpp_fw_weather(eff_mgr, &visited, graphic as *mut c_void, &mut eff_handle);
    *effect(s) = crate::gamecpp::gameops_direct::eff_get(0, &[eff_handle as i64], &[]) as usize;
    effect_reference(*effect(s));
    effect_bounds(s);
    effect_record(s).storm.sustained = true;
    drop(shaper);
    storm_request_route(s);
    fields(s).mState = 2;
}

/// `IsOver`: no effect, or finished.
fn storm_is_over(s: P) -> bool {
    *effect(s) == 0 || fields(s).mState == 6
}

fn cancel_request(s: P) {
    let r = *request(s);
    if r != 0 {
        ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::CancelAutoPathRequest { request: r as u64 });
        dereference(r as u64);
        *request(s) = 0;
    }
}

/// `RequestRoute`: the old request cancelled, a route requested with the kind's planner.
fn storm_request_route(s: P) {
    cancel_request(s);
    let planner = new_storm_planner(is_rain(fields(s).mType));
    let flags = ee_sim::astar::request::EePathAsgFlags { player: 0, flags: [true; 17] };
    let from = sm(s).start;
    let to = sm(s).goal;
    *request(s) = ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::RequestPath {
        player: 0,
        from: (from[0], from[1]),
        to: (to[0], to[1]),
        flags,
        kind: 1,
        revs: 500,
        modifier: handle(&planner) as usize as u64,
        unlimited: false,
    })
    .request() as P;
    drop(planner);
}

/// `TakePath`: the finished route reversed (to pop from the back); the request released.
fn take_path(s: P) {
    let r = *request(s);
    let tiles = path_tiles(r as u64);
    let path = &mut sm(s).path;
    path.clear();
    for &t in tiles.iter().rev() {
        path.push(t);
    }
    dereference(r as u64);
    *request(s) = 0;
}

/// `Release`: the route request cancelled, the effect ended and released.
fn storm_release(s: P) {
    cancel_request(s);
    if *effect(s) == 0 {
        return;
    }
    effect_record(s).storm.sustained = false;
    end_effect(s);
    effect_release(*effect(s));
    *effect(s) = 0;
}

/// `Load`: the route, the areas, the effect's handle (as the pointer, until `Restore`), the step's members; always 0.
fn storm_load(s: P, f: Pf) -> i32 {
    let mut count: u32 = 0;
    let mut r = f.read_ulong(&mut count);
    if r != 0 {
        return 0;
    }
    sm(s).path.resize(count as usize, [0, 0]);
    for i in 0..count as usize {
        if r == 0 {
            r = point_io(&mut sm(s).path[i], f, false);
        }
    }
    if r != 0 {
        return 0;
    }
    let mut bounds = area(s);
    rect_io(&mut bounds, f, false);
    point_io(&mut sm(s).start, f, false);
    point_io(&mut sm(s).goal, f, false);
    rect_io(&mut bounds, f, false);
    sm(s).area.set(bounds);
    let mut buf = [0u8; 4];
    r = super::cpp_file_read_bytes(f.0, &mut buf) as i64;
    sm(s).pending_effect = u32::from_ne_bytes(buf);
    let k = fields(s);
    if r == 0
        && f.read_f32(&mut k.mTargetIntensity) == 0
        && f.read_f32(&mut k.mIntensity) == 0
        && f.read_f32(&mut k.mStep) == 0
        && f.read_long(&mut k.mType) == 0
        && f.read_long(&mut k.mState) == 0
        && f.read_ulong(&mut k.mNextMoveTime) == 0
        && f.read_bool(&mut k.mIsSevere) == 0
    {
        f.read_ulong(&mut k.mEndTime);
    }
    0
}

/// `Restore` (RepairPointers): the effect from its saved handle (9 when it is gone), an empty route's effect not
/// sustained, the name again; a routing storm routes again (state 8).
fn storm_restore(s: P) -> i32 {
    let mut result = 0;
    let handle = std::mem::take(&mut sm(s).pending_effect);
    *effect(s) = crate::gamecpp::gameops_direct::eff_get(0, &[handle as i64], &[]) as usize;
    if *effect(s) != 0 {
        effect_reference(*effect(s));
    } else {
        *effect(s) = 0;
        result = 9;
    }
    if sm(s).path.is_empty() && *effect(s) != 0 {
        effect_record(s).storm.sustained = false;
    }
    if fields(s).mState == 2 {
        fields(s).mState = 8;
    }
    result
}

/// `Save`: as `Load`; always 0.
fn storm_save(s: P, f: Pf) -> i32 {
    let count = sm(s).path.len() as u32;
    let mut r = f.write_ulong(count);
    if r != 0 {
        return 0;
    }
    for i in 0..count as usize {
        if r == 0 {
            r = point_io(&mut sm(s).path[i], f, true);
        }
    }
    if r != 0 {
        return 0;
    }
    rect_io(&mut area(s), f, true);
    point_io(&mut sm(s).start, f, true);
    point_io(&mut sm(s).goal, f, true);
    rect_io(&mut area(s), f, true);
    let handle = effect_record(s).handle;
    let k = *fields(s);
    if f.write_ulong(handle) == 0
        && f.write_f32(k.mTargetIntensity) == 0
        && f.write_f32(k.mIntensity) == 0
        && f.write_f32(k.mStep) == 0
        && f.write_long(k.mType) == 0
        && f.write_long(k.mState) == 0
        && f.write_ulong(k.mNextMoveTime) == 0
        && f.write_bool(k.mIsSevere) == 0
    {
        f.write_ulong(k.mEndTime);
    }
    0
}

/// The step's host (ee_sim app storm.rs): each fact one case.
struct Host<'a>(P, &'a ee_base::random::RandomStream);

impl StormHost for Host<'_> {
    fn request(&mut self) -> Option<bool> {
        let r = *request(self.0);
        if r == 0 {
            None
        } else {
            Some(is_done(r as u64))
        }
    }
    fn take_path(&mut self) {
        take_path(self.0);
    }
    fn request_route(&mut self) {
        storm_request_route(self.0);
    }
    fn path_len(&mut self) -> usize {
        sm(self.0).path.len()
    }
    fn distance_squared(&mut self, goal: bool) -> i32 {
        // the effect's centre to the goal or the route's next tile (U2DPoint<long>::DistanceToSquared)
        let c = storm_center(*effect(self.0));
        let t = target(self.0, goal);
        let (dx, dy) = (c[0].wrapping_sub(t[0]), c[1].wrapping_sub(t[1]));
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
    }
    fn pop_path(&mut self) {
        sm(self.0).path.pop();
    }
    fn move_to(&mut self, goal: bool) {
        let t = target(self.0, goal);
        let mut bounds = area(self.0);
        super::ro_views::ee_gamecpp_fx_storm_move(*effect(self.0) as *mut c_void, t[0], t[1], &mut bounds);
        sm(self.0).area.set(bounds);
    }
    fn tile_count(&mut self) -> u32 {
        effect_tile_count(*effect(self.0))
    }
    fn end_effect(&mut self) {
        end_effect(self.0);
    }
    fn set_effect_intensity(&mut self, intensity: f32) {
        if *effect(self.0) != 0 {
            effect_record(self.0).storm.intensity = intensity;
        }
    }
    fn game_speed(&mut self) -> f32 {
        super::records::g_rts().mGameSpeed
    }
    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        self.1.generate() * (max - min) + min
    }
    fn random(&mut self) -> f32 {
        self.1.generate()
    }
    fn reset_color(&mut self) {
        // `mManager->mC18 = gStormColor` (a default GEColor: white)
        ef(sm(self.0).manager).mC18 = ee_base::math::types::GeColor { red: 1.0, green: 1.0, blue: 1.0 };
    }
}

/// The goal (`goal`) or the route's next tile (`mPath.back()`).
fn target(s: P, goal: bool) -> [i32; 2] {
    let st = sm(s);
    if goal {
        st.goal
    } else {
        *st.path.last().expect("a route")
    }
}

/// The effect ended now (its elapsed time its duration).
fn end_effect(s: P) {
    let r = effect_record(s);
    r.storm.elapsed = r.storm.duration as f32; // the C++'s implicit unsigned -> float
}

/// The storm's area from its effect's tiles (`ee_gamecpp_fx_storm_bounds`).
fn effect_bounds(s: P) {
    let record = effect_record(s) as *mut EeGfxEffectRecord as *const c_void;
    let mut bounds = area(s);
    super::ro_views::ee_gamecpp_fx_storm_bounds(record, &mut bounds);
    sm(s).area.set(bounds);
}

/// `Step`: ee_sim app storm.rs's step over the host, then its STRM record (TEST ONLY).
fn storm_step(s: P, time: u32, env: &Environment, recording: &Recording) {
    // the record copied in and back, as ee_app_storm_step did (no host operation touches it)
    let mut k = *fields(s);
    st::step(&mut k, &mut Host(s, &env.random), time);
    *fields(s) = k;
    capture_storm(s, 1, time, recording);
}

/// STRM (TEST ONLY): a storm's state after its creation (phase 0) and each step (1, with its time).
fn capture_storm(s: P, phase: u32, time: u32, recording: &Recording) {
    if !recording.active() {
        return;
    }
    let k = *fields(s);
    let mut r = Payload::default();
    r.u32(phase);
    r.u32(time as u32);
    r.i32(k.mType as i32);
    r.i32(k.mState as i32);
    r.f32(k.mTargetIntensity);
    r.f32(k.mIntensity);
    r.f32(k.mStep);
    r.u32(k.mNextMoveTime as u32);
    r.u32(k.mEndTime as u32);
    r.u32(k.mIsSevere as u32);
    let (start, goal, a) = (sm(s).start, sm(s).goal, area(s));
    for v in [start[0], start[1], goal[0], goal[1], a.top, a.left, a.bottom, a.right] {
        r.i32(v as i32);
    }
    r.u32(sm(s).path.len() as u32);
    for p in sm(s).path.clone() {
        r.i32(p[0] as i32);
        r.i32(p[1] as i32);
    }
    r.u32((*request(s) != 0) as u32);
    if *effect(s) != 0 {
        let c = storm_center(*effect(s));
        r.i32(c[0] as i32);
        r.i32(c[1] as i32);
        r.u32(effect_tile_count(*effect(s)));
    } else {
        r.u32(0xffff_ffff);
    }
    recording.commit(u32::from_le_bytes(*b"STRM"), &r.0);
}

/// EE-SIM --app-sweep's storms (TEST ONLY): the weather on, one storm of each kind, each recorded (STRM phase 0).
pub fn ee_gamecpp_capture_storm_sweep(world: &dyn ee_sim::world::game_hooks::GameWorld, recording: &Recording) {
    let m = super::records::g_fields().mEnvironmentManager as P;
    if !recording.active() || m == 0 {
        return;
    }
    ee_gamecpp_env_set_enabled(m as *mut c_void, true);
    let env = owner(m).expect("live weather manager");
    for kind in [STORM_RAIN, STORM_SNOW, STORM_HURRICANE, STORM_BLIZZARD] {
        let s = new_storm(kind, m);
        storm_begin(world, &env, s);
        capture_storm(s, 0, 0, recording);
        let storm = sm(s);
        env.add_storm(m, s, &storm.fields, storm.area.clone());
    }
}

// ---- the environment manager (p: an EEEnvironmentManager*)

/// The manager's numbers (`EeEnvironmentFields`, ee_sim records.rs: its cast).
pub(super) fn ef<'a>(m: P) -> &'a mut ee_sim::records::EeEnvironmentFields {
    // SAFETY: the live manager's record, used before the next C++ call
    crate::gamecpp::records::env_mut(m)
}

pub(super) fn new_manager(environment: Arc<Environment>) -> P {
    let fields = EeEnvironmentFields {
        environment,
        mState: 0,
        mNextStep: 0,
        mIsEnabled: false,
        mL50: 0,
        mC18: Default::default(),
        mC24: Default::default(),
        mWind: 1.25e-06,
        mWindTarget: 1.25e-06,
        mWindRate: 1.3333333e-06,
        mInterval: 5000,
        mMaxStorms: 3,
        mF40: 0.25,
        mF44: 0.75,
    };
    Box::into_raw(Box::new(fields)) as P
}

/// Retain the live manager's owner before any callback can mutate its fields.
pub(crate) fn owner(m: P) -> Option<Arc<Environment>> {
    if m == 0 {
        return None;
    }
    let manager = super::records::ref_of::<EeEnvironmentFields>(core::ptr::with_exposed_provenance(m));
    Some(Arc::clone(&manager.environment))
}

/// A staged manager contributes no snow until installed.
pub(super) fn install_manager(manager: P) {
    if let Some(env) = owner(manager) {
        env.install_manager(manager);
    }
}

pub(crate) fn delete_manager(m: P) {
    if m != 0 {
        ee_gamecpp_env_delete_storms(core::ptr::with_exposed_provenance_mut(m));
        let manager = super::take_boxed::<EeEnvironmentFields>(m);
        manager.environment.uninstall_manager(m);
    }
}

/// `Step`: the storms and the wind, a finished state cleared, the next step by the game speed (the time of day the
/// C++ read for them is unused).
pub fn ee_gamecpp_env_step(manager: *mut c_void, time: u32, recording: &Recording) {
    let m = manager as P;
    let env = owner(m).expect("live weather manager");
    update_storms(m, time, &env, recording);
    update_wind(m, &env);
    let state = &mut ef(m).mState;
    if *state == 2 {
        *state = 0;
    }
    let interval = ef(m).mInterval;
    let next = um::lrintf(super::records::g_rts().mGameSpeed * interval as f32) as i32;
    ef(m).mNextStep = (next as u32).wrapping_add(time);
}

/// `UpdateStorms`: each storm stepped, the ones over released and deleted; then a roll for a new storm below the
/// limit that never makes one (the roll, its extra draw and the rain effect's lookup are all it does).
fn update_storms(m: P, time: u32, env: &Environment, recording: &Recording) {
    let storms = env.storm_handles(m);
    let mut remaining = storms.len();
    for (i, s) in storms.into_iter().enumerate().rev() {
        storm_step(s, time, env, recording);
        if storm_is_over(s) {
            storm_release(s);
            env.remove_storm(m, i);
            remaining -= 1;
            delete_storm(s);
        }
    }
    let max = ef(m).mMaxStorms as u32;
    if (remaining as u64) < max as u64 && (env.random.generate() * (1.0 - 0.0001) + 0.0001) <= 0.2 {
        env.random.generate();
        env.graphic_effects().get(EFFECT_RAIN as u32);
    }
}

/// The wind's step toward `target` by `rate`: the new wind.
pub fn wind_toward(wind: f32, target: f32, rate: f32) -> f32 {
    if wind < target {
        let w = wind + rate;
        if w > target {
            target
        } else {
            w
        }
    } else {
        let w = wind - rate;
        if w < target {
            target
        } else {
            w
        }
    }
}

/// The rate that reaches `target` from `wind` in about fifteen steps (the C++'s `/ 15.0` in double), clamped.
pub fn wind_rate(wind: f32, target: f32) -> f32 {
    let delta = target - wind;
    let step = ((if delta < 0.0 { -delta } else { delta }) as f64 / 15.0) as f32;
    let at_least = if step > WIND_STEP_MINIMUM { step } else { WIND_STEP_MINIMUM };
    if at_least < WIND_STEP_MAXIMUM {
        at_least
    } else {
        WIND_STEP_MAXIMUM
    }
}

/// `UpdateWind`: one step toward the target; there, a new random target and its rate.
fn update_wind(m: P, env: &Environment) {
    let wind = ef(m).mWind;
    let target = ef(m).mWindTarget;
    if wind != target {
        let rate = ef(m).mWindRate;
        ef(m).mWind = wind_toward(wind, target, rate);
    } else {
        let target = env.random.generate() * (WIND_MAXIMUM - WIND_MINIMUM) + WIND_MINIMUM;
        ef(m).mWindTarget = target;
        if wind != target {
            ef(m).mWindRate = wind_rate(wind, target);
        }
    }
}

/// `Load`: the storms (each a new unknown storm loaded), the state, the wind, the timing and the colours; the first
/// read error.
pub(super) fn load(m: P, f: Pf) -> i32 {
    let mut count: u32 = 0;
    let mut r = f.read_ulong(&mut count);
    if r != 0 {
        return r as i32;
    }
    let env = owner(m).expect("live weather manager");
    env.clear_storms(m);
    for _ in 0..count {
        let s = new_storm(STORM_UNKNOWN, m);
        if r == 0 {
            r = storm_load(s, f) as i64;
        }
        let storm = sm(s);
        env.add_storm(m, s, &storm.fields, storm.area.clone());
    }
    if r != 0 {
        return r as i32;
    }
    if {
        r = f.read_long(&mut ef(m).mState);
        r == 0
    } && {
        r = f.read_f32(&mut ef(m).mWind);
        r == 0
    } && {
        r = f.read_f32(&mut ef(m).mWindTarget);
        r == 0
    } && {
        r = f.read_f32(&mut ef(m).mWindRate);
        r == 0
    } && {
        r = f.read_ulong(&mut ef(m).mNextStep);
        r == 0
    } && {
        r = f.read_long(&mut ef(m).mInterval);
        r == 0
    } && {
        let mut c = [ef(m).mC24.red, ef(m).mC24.green, ef(m).mC24.blue];
        r = ee_render::geval::values::ee_ge_color_load(&mut c, f.0 as *mut c_void) as _;
        ef(m).mC24.red = c[0];
        ef(m).mC24.green = c[1];
        ef(m).mC24.blue = c[2];
        r == 0
    } && {
        let mut c = [ef(m).mC18.red, ef(m).mC18.green, ef(m).mC18.blue];
        r = ee_render::geval::values::ee_ge_color_load(&mut c, f.0 as *mut c_void) as _;
        ef(m).mC18.red = c[0];
        ef(m).mC18.green = c[1];
        ef(m).mC18.blue = c[2];
        r == 0
    } {
        r = f.read_ulong(&mut ef(m).mL50);
    }
    r as i32
}

/// `RepairPointers`: the loaded storms reconnected, the ones that fail deleted; 0.
pub fn ee_gamecpp_env_repair(manager: *mut c_void) -> i32 {
    let m = manager as P;
    let env = owner(m).expect("live weather manager");
    for (i, s) in env.storm_handles(m).into_iter().enumerate().rev() {
        if storm_restore(s) != 0 {
            delete_storm(s);
            env.remove_storm(m, i);
        }
    }
    0
}

/// `Save`: as `Load`; the first write error.
pub(super) fn save(m: P, f: Pf) -> i32 {
    let storms = owner(m).expect("live weather manager").storm_handles(m);
    let count = storms.len() as u32;
    let mut r = f.write_ulong(count);
    if r != 0 {
        return r as i32;
    }
    for s in storms {
        if r == 0 {
            r = storm_save(s, f) as i64;
        }
    }
    if r != 0 {
        return r as i32;
    }
    if {
        r = f.write_long(ef(m).mState);
        r == 0
    } && {
        r = f.write_f32(ef(m).mWind);
        r == 0
    } && {
        r = f.write_f32(ef(m).mWindTarget);
        r == 0
    } && {
        r = f.write_f32(ef(m).mWindRate);
        r == 0
    } && {
        r = f.write_ulong(ef(m).mNextStep);
        r == 0
    } && {
        r = f.write_long(ef(m).mInterval);
        r == 0
    } && {
        let c = ef(m).mC24;
        r = ee_render::geval::values::ee_ge_color_save(&[c.red, c.green, c.blue], f.0 as *mut c_void) as _;
        r == 0
    } && {
        let c = ef(m).mC18;
        r = ee_render::geval::values::ee_ge_color_save(&[c.red, c.green, c.blue], f.0 as *mut c_void) as _;
        r == 0
    } {
        r = f.write_ulong(ef(m).mL50);
    }
    r as i32
}

/// `SetEnabled`: off deletes every storm and unloads the rain and snow effects, on loads them.
pub fn ee_gamecpp_env_set_enabled(manager: *mut c_void, enabled: bool) {
    let m = manager as P;
    let on = &mut ef(m).mIsEnabled;
    if *on == enabled {
        return;
    }
    *on = enabled;
    if !enabled {
        ee_gamecpp_env_delete_storms(manager);
    }
    crate::preload_media::effect_batch([EFFECT_RAIN, EFFECT_SNOW], enabled);
}

/// `DeleteStorms`: every storm released and deleted, the list emptied (and freed: the manager's destructor calls
/// this; a later storm makes a new one).
pub fn ee_gamecpp_env_delete_storms(manager: *mut c_void) {
    let m = manager as P;
    let env = owner(m).expect("live weather manager");
    for s in env.storm_handles(m).into_iter().rev() {
        storm_release(s);
        delete_storm(s);
    }
    env.clear_storms(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_weather_releases_staged_storms_without_dereferencing_saved_ids() {
        let env = Arc::new(Environment::default());
        let manager = new_manager(env.clone());
        let file = super::super::persistent::MemFile::new(128, 1);
        let data = Pf(file.0);
        assert_eq!(data.write_ulong(1), 0);
        // Empty route, two rectangles and the start/goal tile coordinates.
        for _ in 0..13 {
            assert_eq!(data.write_ulong(0), 0);
        }
        assert_eq!(data.write_ulong(0x1234), 0);
        super::super::cpp_file_rewind(file.0);
        assert_ne!(load(manager, data), 0);
        let staged = env.storm_handles(manager);
        assert_eq!(staged.len(), 1);
        assert_eq!(sm(staged[0]).pending_effect, 0x1234);
        assert_eq!(*effect(staged[0]), 0);
        delete_manager(manager);
        assert!(env.storm_handles(manager).is_empty());
    }

    #[test]
    fn weather_stays_with_its_owner_during_replacement() {
        assert_eq!(core::mem::offset_of!(EeEnvironmentFields, mState), 0);
        assert!(owner(0).is_none());
        delete_manager(0);
        install_manager(0);
        let a = Arc::new(Environment::default());
        let b = Arc::new(Environment::default());
        let first = new_manager(a.clone());
        let replacement = new_manager(a.clone());
        let independent = new_manager(b.clone());
        assert!(Arc::ptr_eq(&owner(first).unwrap(), &a));
        assert!(Arc::ptr_eq(&owner(independent).unwrap(), &b));
        assert_eq!(ef(first).mInterval, 5000);
        assert!(!ef(first).mIsEnabled);
        install_manager(first);
        install_manager(replacement);
        delete_manager(first);
        let snow = EeAppStormFields { mType: STORM_SNOW, ..Default::default() };
        a.add_storm(replacement, 9, &snow, StormArea::default());
        assert!(a.in_snow([0, 0]));
        assert!(!b.in_snow([0, 0]));
        a.clear_storms(replacement);
        delete_manager(replacement);
        delete_manager(independent);
        assert_eq!(Arc::strong_count(&a), 1);
        assert_eq!(Arc::strong_count(&b), 1);
    }

    #[test]
    fn the_rectangles_grow_clamped_in_the_cpp_order() {
        let r = StormRect::at([2, 50]).grown(4, 52);
        assert_eq!(r, StormRect { bottom: 52, left: 0, right: 6, top: 46 });
        assert!(r.contains([0, 46]) && r.contains([6, 52]) && !r.contains([7, 50]));
        assert_eq!(std::mem::size_of::<StormRect>(), 4 * std::mem::size_of::<i32>());
        let a = r.astar();
        assert_eq!((a.bottom, a.left, a.right, a.top), (52, 0, 6, 46));
    }

    #[test]
    fn the_wind_steps_and_its_rate_clamps() {
        assert_eq!(wind_toward(1.0, 2.0, 0.5), 1.5);
        assert_eq!(wind_toward(1.0, 1.2, 0.5), 1.2);
        assert_eq!(wind_toward(2.0, 1.0, 0.5), 1.5);
        assert_eq!(wind_toward(2.0, 1.9, 0.5), 1.9);
        assert_eq!(wind_rate(WIND_MINIMUM, WIND_MINIMUM + 1e-12), WIND_STEP_MINIMUM);
        assert_eq!(wind_rate(0.0, 1.0), WIND_STEP_MAXIMUM);
        let d = WIND_MAXIMUM - WIND_MINIMUM;
        assert_eq!(wind_rate(WIND_MINIMUM, WIND_MAXIMUM), (d as f64 / 15.0) as f32);
    }
}
