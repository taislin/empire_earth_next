//! The saved world's chunk (was EEPWorldHelper.cpp, 0x14bd64..0x14c6b1): the helper's constructors, `Load`, `Save`
//! and `Restore`, the teams' load and save, and the host of ee_sim's world_save.rs (the running state from save
//! 0.254 on: the unit chain, the stepped units, the forests, the computer players' schedule, the tiles', regions' and
//! players' units, the ghosts the goals hold, the other systems' parts), with its two parts of this file (the tech
//! nodes not allowed, 0.282; the tiles' terrain types, 0.283) and the loaded ghosts' making. Each C++ call or member
//! is a case of EEPWorldHelper.cpp's `EEPWorldOp` ([`super::EeGameCpp`]'s lane C section).
//!
//! The helper's plain members from `mTimeOfDay` to `mUsingCarbon` are read in place ([`EePWorldHelperFields`]).

#![allow(non_snake_case)]
// the C++'s `inMajorVersion <= 0` on unsigned versions, kept as written
#![allow(clippy::unnecessary_cast, clippy::missing_safety_doc, clippy::absurd_extreme_comparisons)]

use crate::gamecpp::pobj;
use std::ffi::c_void;

use ee_base::fs::CppFile;
use ee_base::math::types::GeTransformation;
use ee_sim::ai::next_game::schedule;
use ee_sim::app::active_ffi::{active_list, active_set_list, ee_app_active_set};
use ee_sim::astar::cm_file::ee_astar_cm_load_regions;
use ee_sim::astar::cm_io;
use ee_sim::astar::pm::{load_part, save_part, SavedPart};
use ee_sim::combat::regions::{regions_order, regions_restore, EeCombatUnitRegions};
use ee_sim::cp::player_game::{apply_loaded_zones, cp_state_block, LoadedCpBlock};
use ee_sim::save_versions::*;
use ee_sim::units::group_host::{ee_units_groups_load_active, ee_units_groups_save_active};
use ee_sim::units::player_save::EeUnitsPlayerSaveIo;
use ee_sim::units::save_prim::game::ee_units_save_primitive;
use ee_sim::units::world_save::*;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
use ee_sim::world::view::{ClassView, MapView};

use super::persistent::{after_load, Pf, PF_BEYOND_END, PF_OK};
use super::{h, hp, O, P};

/// `EEPWorldHelper`'s members from `mTimeOfDay` (+0x1c) to `mUsingCarbon` (+0x3b), in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePWorldHelperFields {
    pub mTimeOfDay: f32,
    pub mZoom: f32,
    pub mGameSpeed: f32,
    pub mPopulationLimit: u32,
    pub mNumberOfWondersToWin: u32,
    pub mTownIDCounter: i32,
    pub mHerdIDCounter: u16,
    pub mC36: i8,
    pub mVictoryEnabled: bool,
    pub mUnitImprovementsAllowed: bool,
    pub mTeamsLocked: bool,
    pub mCheatsEnabled: bool,
    pub mUsingCarbon: bool,
}

/// The host's context: the file and its version (null at the first tick's restore).
struct PwCtx {
    file: P,
    major: u32,
    minor: u32,
}

/// `EEPWorldHelper::mScenarioManager` (after the tag; EESaveLoad.cpp's static_assert).
fn scenario_of<'a>(helper: P) -> &'a mut P {
    // SAFETY: a live helper's member, used before the next C++ call that changes it
    unsafe { &mut *(helper as *mut P).add(1) }
}

/// `&EEPWorldHelper::mTimeOfDay`: the plain members after the tag and the scenario manager (EESaveLoad.cpp's
/// static_assert).
fn fields(helper: P) -> *mut EePWorldHelperFields {
    (helper + 2 * std::mem::size_of::<P>()) as *mut EePWorldHelperFields
}

/// `&gWorld.mUnits` (the chain's head: its one member, `mFirst`, is what a unit link's pointer reaches).
fn chain_head() -> P {
    super::records::g_world() + core::mem::offset_of!(super::global_objects::WorldM, mUnits)
}

fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's RTSUnit record, used before the next C++ call that changes it
    unsafe { &mut *crate::gamecpp::records::un_rts(u) }
}

fn unf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    crate::gamecpp::records::un(u)
}

fn cxf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    crate::gamecpp::records::cx(cx)
}

fn num_players() -> u32 {
    super::message::num_players()
}

/// `gWorld.mMap` (0: none).
fn map() -> P {
    super::map::world_map()
}

/// The map's `mSize` (tiles per side).
fn map_size(map: P) -> i64 {
    // SAFETY: the world's map, read on the thread that holds the world
    let token = crate::gamecpp::records::world_read();
    // SAFETY: as above
    unsafe { MapView::of(&token, map as u64) }.map_or(0, |m| m.size())
}

/// The map's `mTiles[i]`.
fn map_tile_at(map: P, i: i64) -> P {
    if map == 0 {
        return 0;
    }
    super::map::map_rts_tile(map, i)
}

fn player(i: u64) -> P {
    crate::gamecpp::records::g_player(i as usize)
}

/// `EEPlayer::GetUnit(id)` (rts units.rs, through the shims' FFI).
#[cfg(not(test))]
fn player_unit(pl: P, id: u32) -> P {
    crate::rts::units::player_unit(&mut ee_base::shim::ShimFfi, pl, id)
}
#[cfg(test)]
fn player_unit(_: P, _: u32) -> P {
    0
}

fn unit_id(u: P) -> u32 {
    rts(u).mUnitID
}

fn world_unit(id: u32) -> P {
    crate::gamecpp::gameops_direct::world_unit(0, &[id as i64], &[]) as usize
}

/// `EEPWorldHelper()`: no teams, improvements, team lock and cheats allowed.
pub(super) fn ee_gamecpp_pwh_init(helper: *mut c_void) {
    let helper = helper as P;
    *scenario_of(helper) = 0;
    super::teams::helper_new(helper);
    // SAFETY: the helper's members
    unsafe {
        *fields(helper) = EePWorldHelperFields {
            mUnitImprovementsAllowed: true,
            mTeamsLocked: true,
            mCheatsEnabled: true,
            ..Default::default()
        };
    }
}

/// `EEPWorldHelper(EEWorld&)`: the world's teams, time of day, zoom, speed, limits, victory and cheat settings and id
/// counters.
pub(super) fn ee_gamecpp_pwh_from_world(helper: *mut c_void, world: *mut c_void) {
    let (helper, w) = (helper as P, world as P);
    *scenario_of(helper) = 0;
    let f = fields(helper);
    // SAFETY: the helper's and the world's members, each read before the next C++ call
    unsafe {
        (*f).mTimeOfDay = crate::gamecpp::records::world(w).mTimeOfDay;
        (*f).mZoom = super::camera_io::zoom();
        (*f).mGameSpeed = crate::gamecpp::records::world_rts(w).mGameSpeed;
        (*f).mPopulationLimit = crate::gamecpp::records::world_rts(w).mPopulationLimit as u32;
        (*f).mNumberOfWondersToWin = crate::gamecpp::records::world(w).mNumberOfWondersToWin;
        (*f).mC36 = 0;
    }
    super::teams::helper_from_world(helper);
    // SAFETY: as above
    unsafe {
        (*f).mVictoryEnabled = crate::gamecpp::records::world(w).mVictoryEnabled;
        (*f).mUnitImprovementsAllowed = crate::gamecpp::records::world(w).mUnitImprovementsAllowed;
        (*f).mTeamsLocked = crate::gamecpp::records::world(w).mTeamsLocked;
        (*f).mCheatsEnabled = crate::gamecpp::records::world(w).mCheatsEnabled;
        (*f).mTownIDCounter = crate::gamecpp::records::world(w).mTownIDCounter;
        (*f).mHerdIDCounter = crate::gamecpp::records::world(w).mHerdIDCounter;
        (*f).mUsingCarbon = crate::gamecpp::records::world(w).mUsingCarbon;
    }
}

/// `EEPWorldHelper::Load`: the teams, world settings and id counters (the Carbon flag from 0.239 on), the running
/// state (from 0.254: world_save.rs), then the chat log and the main game form; only the form's error.
pub fn ee_gamecpp_pwh_load(helper: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    super::teams::helper_load(helper, major, minor, file);
    // SAFETY: the helper's live record
    let f = unsafe { &mut *fields(helper) };
    file.read_ulong(&mut f.mNumberOfWondersToWin);
    file.read_f32(&mut f.mTimeOfDay);
    file.read_i8(&mut f.mC36);
    file.read_f32(&mut f.mZoom);
    file.read_ulong(&mut f.mPopulationLimit);
    file.read_f32(&mut f.mGameSpeed);
    file.read_bool(&mut f.mVictoryEnabled);
    file.read_bool(&mut f.mUnitImprovementsAllowed);
    file.read_bool(&mut f.mTeamsLocked);
    file.read_bool(&mut f.mCheatsEnabled);
    file.read_long(&mut f.mTownIDCounter);
    file.read_u16(&mut f.mHerdIDCounter);
    if major <= 0 && minor < 0xef {
        f.mUsingCarbon = false;
    } else {
        file.read_bool(&mut f.mUsingCarbon);
    }
    if EESaveHasLiveState(major, minor) {
        let mut ctx = PwCtx { file: file.0, major, minor };
        // SAFETY: the context lives for the call; the host answers its operations
        ee_units_world_load_live(core::ptr::from_mut(&mut ctx).cast(), ee_gamecpp_pworld_host);
    }
    // SAFETY: the live file (the chat log's; the tests have no screens)
    #[cfg(not(test))]
    unsafe {
        crate::screens::chat_log_ffi::ee_screens_chat_log_load(file.0 as *mut c_void)
    };
    main_form_io(file, major, minor, false)
}

/// `gUIManager->GetMainGameForm()->Load` / `Save`: its two blinking flags (screens hud_more_ffi.rs).
fn main_form_io(file: Pf, major: u32, minor: u32, save: bool) -> i32 {
    #[cfg(not(test))]
    {
        let f = crate::gamecpp::records::main_form().expect("the main game form");
        if save {
            crate::screens::hud_more_ffi::ee_screens_mff_save(f.mInfoBlinking, f.mIsButtonBlinking, file.0) as i32
        } else {
            let (info, button) = (
                std::ptr::from_mut(&mut f.mInfoBlinking) as usize,
                std::ptr::from_mut(&mut f.mIsButtonBlinking) as usize,
            );
            crate::screens::hud_more_ffi::ee_screens_mff_load(info, button, major as u32, minor as u32, file.0) as i32
        }
    }
    #[cfg(test)]
    {
        let _ = (file, major, minor, save);
        0
    }
}

/// `EEPWorldHelper::Save`: as Load's order (the Carbon flag always), the running state, the chat log and the main game
/// form; only the form's error.
pub fn ee_gamecpp_pwh_save(helper: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    super::teams::helper_save(helper, file);
    // SAFETY: the helper's members (no C++ call changes them while they are written)
    let f = unsafe { *fields(helper) };
    file.write_ulong(f.mNumberOfWondersToWin);
    file.write_f32(f.mTimeOfDay);
    file.write_i8(f.mC36);
    file.write_f32(f.mZoom);
    file.write_ulong(f.mPopulationLimit);
    file.write_f32(f.mGameSpeed);
    file.write_bool(f.mVictoryEnabled);
    file.write_bool(f.mUnitImprovementsAllowed);
    file.write_bool(f.mTeamsLocked);
    file.write_bool(f.mCheatsEnabled);
    file.write_long(f.mTownIDCounter);
    file.write_u16(f.mHerdIDCounter);
    file.write_bool(f.mUsingCarbon);
    if EESaveHasLiveState(major, minor) {
        let mut ctx = PwCtx { file: file.0, major, minor };
        // SAFETY: as Load's
        ee_units_world_save_live(core::ptr::from_mut(&mut ctx).cast(), ee_gamecpp_pworld_host);
    }
    // SAFETY: the live file (the chat log's; the tests have no screens)
    #[cfg(not(test))]
    unsafe {
        crate::screens::chat_log_ffi::ee_screens_chat_log_save(file.0 as *mut c_void)
    };
    main_form_io(file, major, minor, true)
}

/// `EEPWorldHelper::Restore`: the loaded teams, world settings and id counters into the game state (and its scenario
/// manager, if any).
pub fn ee_gamecpp_pwh_restore(helper: *mut c_void, state: *mut c_void) {
    let (helper, st) = (helper as P, state as P);
    let scenario = *scenario_of(helper);
    if scenario != 0 {
        super::persist_save::set_scenario(st, scenario);
    }
    super::teams::helper_to_state(helper);
    // SAFETY: the helper's, the state's and its options' members, no C++ call between
    unsafe {
        let f = *fields(helper);
        let t = &mut *crate::gamecpp::records::state_fields(st);
        let o = &mut *crate::gamecpp::records::opt_fields(crate::gamecpp::records::state_options_ptr(st));
        o.mWondersForVictory = f.mNumberOfWondersToWin;
        t.mTimeOfDay = f.mTimeOfDay;
        t.mC4FA = f.mC36;
        t.mZoom = f.mZoom;
        o.mUnitLimit = f.mPopulationLimit;
        t.mGameSpeed = f.mGameSpeed;
        o.mVictory = f.mVictoryEnabled;
        t.mUnitImprovementsAllowed = f.mUnitImprovementsAllowed;
        o.mCheatCodes = f.mCheatsEnabled;
        t.mTeamsLocked = f.mTeamsLocked;
        t.mTownIDCounter = f.mTownIDCounter;
        t.mHerdIDCounter = f.mHerdIDCounter as i16;
        t.mUsingCarbon = f.mUsingCarbon;
    }
}

fn fill(io: &mut EeUnitsWorldIo, i: usize, v: u64) {
    if i < io.cap {
        // SAFETY: the list holds `cap` entries
        unsafe { *io.list.add(i) = v };
    }
}

fn fill_all(io: &mut EeUnitsWorldIo, items: &[P]) -> i64 {
    for (i, &u) in items.iter().enumerate() {
        fill(io, i, u as u64);
    }
    items.len() as i64
}

/// `EESaveIsPrimitive`: the file's primitives (player_save.rs's numbers).
fn is_primitive(op: i32) -> bool {
    use ee_sim::units::player_save::*;
    (EE_UNITS_PLAYER_SAVE_READ_ULONG..=EE_UNITS_PLAYER_SAVE_WRITE_BOOL).contains(&op)
        || op == EE_UNITS_PLAYER_SAVE_READ_USHORT
        || op == EE_UNITS_PLAYER_SAVE_WRITE_USHORT
}

/// The save's part predicates (`EE_UNITS_WORLD_HAS`'s `a`).
fn has_op(which: i64) -> Option<fn(u32, u32) -> bool> {
    Some(match which {
        EE_UNITS_WORLD_HAS_RUNNING_STATE => EESaveHasRunningState,
        EE_UNITS_WORLD_HAS_REGION_ORDER => EESaveHasRegionOrder,
        EE_UNITS_WORLD_HAS_EXPERIMENT_TIMERS => EESaveHasExperimentTimers,
        EE_UNITS_WORLD_HAS_TOWNS => EESaveHasTowns,
        EE_UNITS_WORLD_HAS_TOWN_AREAS => EESaveHasTownAreas,
        EE_UNITS_WORLD_HAS_GHOSTS => EESaveHasGhosts,
        EE_UNITS_WORLD_HAS_GHOST_RESOURCES => EESaveHasGhostResources,
        EE_UNITS_WORLD_HAS_GOAL_GHOSTS => EESaveHasGoalGhosts,
        EE_UNITS_WORLD_HAS_CONTINENT_REGIONS => EESaveHasContinentRegions,
        EE_UNITS_WORLD_HAS_RESOURCE_STATE => EESaveHasResourceState,
        EE_UNITS_WORLD_HAS_PLAYER_UNIT_ORDER => EESaveHasPlayerUnitOrder,
        EE_UNITS_WORLD_HAS_PATH_SEARCHES => EESaveHasPathSearches,
        EE_UNITS_WORLD_HAS_ACTIVE_GROUPS => EESaveHasActiveGroups,
        EE_UNITS_WORLD_HAS_GRAPH_SEARCHES => EESaveHasGraphSearches,
        EE_UNITS_WORLD_HAS_TECH_ALLOWED => EESaveHasTechAllowed,
        EE_UNITS_WORLD_HAS_TILE_TYPES => EESaveHasTileTypes,
        _ => return None,
    })
}

/// The area effects' part (`EEAELoadRunningState` / `EEAESaveRunningState`: screens civ_whole_ffi.rs); None for
/// another part. A save's result is 0.
fn area_effects_part(file: *mut c_void, load: bool, which: i64) -> Option<i64> {
    if which != EE_UNITS_WORLD_PART_AREA_EFFECTS {
        return None;
    }
    #[cfg(not(test))]
    {
        if load {
            return Some(crate::screens::civ_whole_ffi::ee_screens_aes_load(file) as i64);
        }
        crate::screens::civ_whole_ffi::ee_screens_aes_save(file);
    }
    #[cfg(test)]
    let _ = (file, load);
    Some(0)
}

/// `EESaveFilePrimitive`: the file primitives on the saved game's `FSFile` (the index unused).
///
/// # Safety
/// `file` a live `FSFile`; `io` a live record.
unsafe fn file_primitive(file: *mut c_void, op: i32, _index: u32, io: *mut EeUnitsPlayerSaveIo) -> i32 {
    // SAFETY: the caller's contract
    unsafe { ee_units_save_primitive(file, op, io) }
}

/// The parts whose load and save are Rust's: the path manager's three (`EEPathManager::LoadRunningState` ..
/// `SaveGraphSearches`), the computer players' two state blocks (`EECPLoad/SaveExperimentTimers`,
/// `EECPLoad/SaveResourceState`), the continent regions (`EELoad/SaveContinentRegions`) and the active groups
/// (`EELoad/SaveActiveGroups`); a save's result is 0, as the C++ calls' was dropped. None for the other parts.
fn rust_part(file: *mut c_void, load: bool, which: i64) -> Option<i64> {
    let path = |part: SavedPart| {
        if load {
            i64::from(load_part(part, CppFile(file)).err().unwrap_or(0))
        } else {
            save_part(part, CppFile(file));
            0
        }
    };
    let state = |what: u32| {
        // SAFETY: the saved game's file and its primitives
        let (r, loaded) = crate::sim_world::with_world_mut(|world| {
            cp_state_block(world, file as u64, what + load as u32, file_primitive)
        });
        if let Some(block) = loaded {
            ee_sim::world::game_hooks::after_load_world(Box::new(move |w| match block {
                LoadedCpBlock::Timers => w.cp_timers.apply_loaded_timers(),
                LoadedCpBlock::Claims(zones) => {
                    w.cp_timers.apply_loaded_claims();
                    apply_loaded_zones(w, zones);
                }
            }));
        }
        if load {
            i64::from(r)
        } else {
            0
        }
    };
    // SAFETY (the calls below): the saved game's file, its primitives and the game's continent record
    Some(match which {
        EE_UNITS_WORLD_PART_PATH_RUNNING => path(SavedPart::Running),
        EE_UNITS_WORLD_PART_PATH_SEARCHES => path(SavedPart::Searches),
        EE_UNITS_WORLD_PART_GRAPH_SEARCHES => path(SavedPart::GraphSearches),
        EE_UNITS_WORLD_PART_EXPERIMENT_TIMERS => state(0),
        EE_UNITS_WORLD_PART_RESOURCE_STATE => state(2),
        EE_UNITS_WORLD_PART_CONTINENT_REGIONS if load => ({ ee_astar_cm_load_regions(file) }) as i64,
        EE_UNITS_WORLD_PART_CONTINENT_REGIONS => {
            ee_sim::astar::world_view::registered().save_regions(file);
            0
        }
        EE_UNITS_WORLD_PART_ACTIVE_GROUPS if load => ({ ee_units_groups_load_active(file, file_primitive) }) as i64,
        EE_UNITS_WORLD_PART_ACTIVE_GROUPS => {
            ee_units_groups_save_active(file, file_primitive);
            0
        }
        _ => return None,
    })
}

fn part(ctx: &PwCtx, load: bool, which: i64, town_areas: bool) -> i64 {
    #[cfg(test)]
    let _ = town_areas;
    let file = Pf(ctx.file);
    match which {
        EE_UNITS_WORLD_PART_TECH_ALLOWED => {
            if load {
                return load_tech_allowed(file);
            }
            save_tech_allowed(file);
            0
        }
        EE_UNITS_WORLD_PART_TILE_TYPES => {
            if load {
                return load_tile_types(file);
            }
            save_tile_types(file);
            0
        }
        // `EELoadTowns` (the pending towns dropped at the loaded game's first tick) / `EESaveTowns` (ee_sim town_save.rs)
        #[cfg(not(test))]
        EE_UNITS_WORLD_PART_TOWNS if load => {
            let (r, pending) = ee_sim::units::town_save::load_file(file.0, town_areas);
            if pending {
                super::persistent::after_load(towns_clear, 0);
            }
            r as i64
        }
        #[cfg(not(test))]
        EE_UNITS_WORLD_PART_TOWNS => {
            ee_sim::units::town_save::save_file(file.0);
            0
        }
        _ => rust_part(file.0 as *mut c_void, load, which)
            .or_else(|| area_effects_part(file.0 as *mut c_void, load, which))
            .unwrap_or(0),
    }
}

/// The loaded game's own towns from here on (`EELoadTowns`' after-load).
#[cfg(not(test))]
extern "C" fn towns_clear(_: usize) {
    ee_sim::units::town_save::ee_units_towns_clear();
}

extern "C" fn restore_at_first_tick(pending: usize) {
    // SAFETY: the record world_save.rs handed over; the host takes no context at the first tick
    unsafe { ee_units_world_restore(pending as *mut c_void, std::ptr::null_mut(), ee_gamecpp_pworld_host) };
}

/// The host of world_save.rs (was EEPWorldHost): the file's primitives, the version's predicates, the other systems'
/// parts and the world's units by address.
///
/// # Safety
/// `ctx` is null (the first tick's restore) or a live [`PwCtx`]; `io` is a live record.
pub unsafe extern "C" fn ee_gamecpp_pworld_host(ctx: *mut c_void, op: i32, io: *mut EeUnitsWorldIo) -> i64 {
    // SAFETY: the caller's record and context
    let io = unsafe { &mut *io };
    let ctx = ctx as *const PwCtx;
    if is_primitive(op) {
        // SAFETY: a primitive comes with the file's context
        let c = unsafe { &*ctx };
        let mut sio = EeUnitsPlayerSaveIo { i: io.a, f: io.f, b: (io.b != 0) as u8 };
        // SAFETY: the saved game's file
        let r = unsafe { ee_units_save_primitive(c.file as *mut c_void, op, &mut sio) };
        io.a = sio.i;
        io.f = sio.f;
        io.b = sio.b as i64;
        return r as i64;
    }
    let u = io.a as P;
    match op {
        EE_UNITS_WORLD_HAS => {
            // SAFETY: as above
            let c = unsafe { &*ctx };
            match has_op(io.a) {
                Some(has) => has(c.major, c.minor) as i64,
                None => 0,
            }
        }
        // SAFETY: as above
        EE_UNITS_WORLD_PART_LOAD => part(unsafe { &*ctx }, true, io.a, io.b != 0),
        EE_UNITS_WORLD_PART_SAVE => part(unsafe { &*ctx }, false, io.a, false),
        EE_UNITS_WORLD_AFTER_LOAD => {
            after_load(restore_at_first_tick, io.a as usize);
            0
        }
        EE_UNITS_WORLD_DEBUG => {
            h(O::DuDebugOut, 0, &[io.list as usize as i64]);
            0
        }
        EE_UNITS_WORLD_UNIT_ID => unit_id(u) as i64,
        EE_UNITS_WORLD_CHAIN => {
            let mut n = 0;
            let mut c = crate::gamecpp::records::world_units_first();
            while c != 0 {
                fill(io, n, c as u64);
                n += 1;
                // SAFETY: a chained unit's live tile node (`RTSUnitLink`: mNext first)
                c = unsafe { *(ee_sim::ids::TileNodeHandle::opt_raw(rts(c).mTileNode) as *const P) };
            }
            n as i64
        }
        EE_UNITS_WORLD_UNIT => world_unit(io.a as u32) as i64,
        EE_UNITS_WORLD_IN_CHAIN => {
            let node = crate::gamecpp::gameops_direct::un_tile_node(u, &[], &[]) as usize;
            // SAFETY: the unit's live tile node (`RTSUnitLink`: mNext, mPrev)
            (node != 0
                && (unsafe { *(node as *const P).add(1) } != 0 || crate::gamecpp::records::world_units_first() == u))
                as i64
        }
        EE_UNITS_WORLD_TILE_X => rts(u).mTileX as i64,
        EE_UNITS_WORLD_LINK => {
            let to = if io.b != 0 { io.b as P } else { chain_head() };
            crate::gamecpp::sim_calls::unit_link(u, to);
            0
        }
        EE_UNITS_WORLD_STEP_LIST | EE_UNITS_WORLD_STEP_SET | EE_UNITS_WORLD_STEP_DROP | EE_UNITS_WORLD_STEP_ADD => {
            step(op, io)
        }
        EE_UNITS_WORLD_COMPLEX => {
            let u = world_unit(io.a as u32);
            (if u != 0 && rts(u).mObjectKind.mValue == ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT { u } else { 0 })
                as i64
        }
        // the forests are the continent manager's Rust records (player/tech round 12: were EESaveLoad.cpp's cases)
        EE_UNITS_WORLD_FORESTS => {
            let all: Vec<P> = cm_io::forests().into_iter().map(|f| f as P).collect();
            fill_all(io, &all)
        }
        EE_UNITS_WORLD_FOREST_RENEWAL => cm_io::forest_next_renewal(u as u64) as i64,
        EE_UNITS_WORLD_FOREST_TILES => {
            let points = cm_io::area_tile_points(u as u64);
            for (t, p) in points.iter().enumerate() {
                fill(io, t, (p.x as i32 as u32 as u64) | ((p.y as i32 as u32 as u64) << 32));
            }
            points.len() as i64
        }
        EE_UNITS_WORLD_FOREST_AT => ee_sim::astar::world_view::registered().area_at(
            ee_sim::astar::cm_queries::CmArea::Forest,
            io.a as i32,
            io.b as i32,
        ) as i64,
        EE_UNITS_WORLD_FOREST_SET_RENEWAL => {
            cm_io::set_forest_next_renewal(u as u64, io.b as u32);
            0
        }
        EE_UNITS_WORLD_FOREST_SIZE => cm_io::area_tile_count(u as u64) as i64,
        // the computer players' schedule is ee_sim's (AI round 8: ee_sim::ai next_schedule.rs)
        EE_UNITS_WORLD_AI_SCHEDULE => {
            // SAFETY: io's two members are writable
            schedule::ee_ai_schedule_get(&mut io.a, &mut io.b)
        }
        EE_UNITS_WORLD_AI_SET_SCHEDULE => schedule::ee_ai_schedule_set(io.a, io.b),
        EE_UNITS_WORLD_TILE_COUNT => {
            let map = map();
            if map != 0 {
                let size = map_size(map);
                size * size
            } else {
                0
            }
        }
        EE_UNITS_WORLD_TILE_UNITS | EE_UNITS_WORLD_TILE_SET => {
            let tile = map_tile_at(map(), io.a) as *mut ee_sim::world::Tile;
            if tile.is_null() {
                return 0;
            }
            // SAFETY: live `Tile` owned by `map()`
            let tile = unsafe { &mut *tile };
            if op == EE_UNITS_WORLD_TILE_UNITS {
                for (n, &u) in tile.units().iter().enumerate() {
                    fill(io, n, u);
                }
            } else {
                // SAFETY: the list holds the unit
                tile.set_unit_at(io.b as usize, unsafe { *io.list });
            }
            tile.units().len() as i64
        }
        EE_UNITS_WORLD_REGION_ORDER | EE_UNITS_WORLD_REGION_RESTORE => {
            let map = map();
            let table = if map != 0 {
                // SAFETY: live `Map`
                unsafe { crate::rts::map::map_ref(map).unit_regions_handle() }
            } else {
                0
            } as *mut EeCombatUnitRegions;
            if op == EE_UNITS_WORLD_REGION_RESTORE {
                // SAFETY: the list holds `cap` ids
                let ids: Vec<u32> = (0..io.cap).map(|i| unsafe { *io.list.add(i) } as u32).collect();
                // SAFETY: the map's table (or null)
                return regions_restore(unsafe { table.as_mut() }, io.a as u32, &ids) as i64;
            }
            // SAFETY: as above
            let order = regions_order(unsafe { table.as_ref() });
            for (k, &v) in order.iter().enumerate() {
                fill(io, k, v as u64);
            }
            order.len() as i64
        }
        EE_UNITS_WORLD_GHOSTS => {
            let (dead, simple) = gather_ghosts();
            io.a = dead.len() as i64;
            let all: Vec<P> = dead.iter().chain(simple.iter()).copied().collect();
            fill_all(io, &all)
        }
        EE_UNITS_WORLD_GHOST_FIELDS => {
            ghost_fields(u, io);
            0
        }
        EE_UNITS_WORLD_DEREFERENCE => {
            crate::gamecpp::unit_dereference(u);
            0
        }
        EE_UNITS_WORLD_PLAYER_COUNT => num_players() as i64,
        EE_UNITS_WORLD_PLAYER_UNITS
        | EE_UNITS_WORLD_PLAYER_UNIT
        | EE_UNITS_WORLD_PLAYER_SET_LIST
        | EE_UNITS_WORLD_PLAYER_SET_BUCKET => player_op(op, io),
        _ => 0,
    }
}

fn step(op: i32, io: &mut EeUnitsWorldIo) -> i64 {
    // the active unit lists (ee_sim app active.rs: 0 stepped, 1 activation, 2 deactivation) as units
    let which = io.a as u32;
    let cx = io.b as P;
    if op == EE_UNITS_WORLD_STEP_LIST {
        let ids = active_list(which);
        for (i, &id) in ids.iter().enumerate() {
            let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
            fill(io, i, unit as u64);
        }
        return ids.len() as i64;
    }
    if op == EE_UNITS_WORLD_STEP_SET {
        // the references UpdateActiveUnits keeps: the ops below
        // SAFETY: the list holds `cap` units
        let ids: Vec<u32> = (0..io.cap)
            .map(|i| unsafe {
                crate::rts::units::ee_rts_unit_handle_id(crate::gamecpp::records::un_rts(*io.list.add(i) as P))
            })
            .collect();
        active_set_list(which, &ids);
    } else if op == EE_UNITS_WORLD_STEP_DROP {
        crate::gamecpp::unit_dereference(cx);
        if which == 0 {
            crate::gamecpp::unit_dereference(cx);
            ee_app_active_set(unit_id(cx) as u32, false);
        }
    } else {
        crate::gamecpp::unit_reference(cx);
        if which == 0 {
            crate::gamecpp::unit_reference(cx);
            ee_app_active_set(unit_id(cx) as u32, true);
        }
    }
    0
}

fn player_op(op: i32, io: &mut EeUnitsWorldIo) -> i64 {
    let pl = player(io.a as u64);
    if op == EE_UNITS_WORLD_PLAYER_UNIT {
        return if pl != 0 { player_unit(pl, io.b as u32) as i64 } else { 0 };
    }
    if op == EE_UNITS_WORLD_PLAYER_SET_BUCKET {
        // SAFETY: the list holds the unit
        unsafe { (*ee_sim::units::player_objects::buckets_of(pl).add(io.b as usize)).first = *io.list as usize };
        return 0;
    }
    if op == EE_UNITS_WORLD_PLAYER_SET_LIST {
        // SAFETY: the list holds `cap` units
        let order: Vec<P> = (0..io.cap).map(|i| unsafe { *io.list.add(i) } as P).collect();
        let n = order.len();
        crate::gamecpp::records::with_units_mut(|units| {
            let ids: Vec<Option<ee_sim::ids::UnitId>> = order.iter().map(|&h| units.id_of_handle(h as u64)).collect();
            for i in 0..n {
                if let Some(id) = ids[i] {
                    if let Some(u) = units.get_mut(id) {
                        u.rts.mPrevious = if i > 0 { ids[i - 1] } else { None };
                        u.rts.mNext = if i + 1 < n { ids[i + 1] } else { None };
                    }
                }
            }
        });
        let ends = pobj(pl);
        ends.mFirstUnit = ee_sim::units::player_objects::UnitPtrHandle::from_raw(if n == 0 { 0 } else { order[0] });
        ends.mLastUnit = ee_sim::units::player_objects::UnitPtrHandle::from_raw(if n == 0 { 0 } else { order[n - 1] });
        return 0;
    }
    let mut n = 0;
    let mut owned = if pl != 0 { pobj(pl).mFirstUnit.raw() } else { 0 };
    while owned != 0 {
        fill(io, n, owned as u64);
        n += 1;
        owned = crate::gamecpp::records::unit_next(owned);
    }
    n as i64
}

/// 0.272/0.275: a unit a goal holds out of the world, once (simple units too: a gathered tree or mine gone).
fn add_held_ghost(u: P, complex: &mut Vec<P>, simple: &mut Vec<P>) {
    if u == 0 || world_unit(unit_id(u)) == u {
        return;
    }
    let cx = hp(O::FxDynComplex, u, &[]); // (a removed unit's store fields read 0)
    if cx != 0 {
        if !complex.contains(&cx) {
            complex.push(cx);
        }
    } else if !simple.contains(&u) {
        simple.push(u);
    }
}

/// 0.262: the dead attackers the units hold, then (0.272, 0.275) the goals' resources, drop sites and attack targets
/// out of the world: the complex ones first, then the simple ones.
fn gather_ghosts() -> (Vec<P>, Vec<P>) {
    let mut dead: Vec<P> = Vec::new();
    let mut simple: Vec<P> = Vec::new();
    let players = num_players();
    for p in 0..players as u64 {
        let pl = player(p);
        let mut u = if pl != 0 { pobj(pl).mFirstUnit.raw() } else { 0 };
        while u != 0 {
            let cx = crate::gamecpp::records::complex_of(u);
            let attacker = if cx != 0 { crate::gamecpp::records::unit_handle_opt(cxf(cx).mLastAttacker) } else { 0 };
            if !(attacker == 0 || world_unit(unit_id(attacker)) == attacker || dead.contains(&attacker)) {
                dead.push(attacker);
            }
            u = crate::gamecpp::records::unit_next(u);
        }
    }
    for p in 0..players as u64 {
        let pl = player(p);
        let mut u = if pl != 0 { pobj(pl).mFirstUnit.raw() } else { 0 };
        while u != 0 {
            let cx = crate::gamecpp::records::complex_of(u);
            let queues = if cx != 0 { crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) } else { 0 };
            for q in 0..queues {
                let goals = h(O::FxQueueGoalCount, cx, &[q]);
                for g in 0..goals {
                    let goal = hp(O::FxQueueGoalAt, cx, &[q, g]);
                    let attack = hp(O::FxAttackUnitCast, goal, &[]);
                    if attack != 0 {
                        add_held_ghost(hp(O::FxGoalAttackTarget, attack, &[]), &mut dead, &mut simple);
                    } else {
                        let gather = crate::gamecpp::gameops_direct::pw_gather_goal(goal);
                        if gather != 0 {
                            let (resource, storage) = crate::gamecpp::gameops_direct::pw_gather_units(gather);
                            add_held_ghost(resource, &mut dead, &mut simple);
                            add_held_ghost(storage, &mut dead, &mut simple);
                        }
                    }
                }
            }
            u = crate::gamecpp::records::unit_next(u);
        }
    }
    (dead, simple)
}

fn ghost_fields(u: P, io: &mut EeUnitsWorldIo) {
    let r = *rts(u);
    io.v[0] = r.mUnitID as i64;
    let class = crate::gamecpp::records::unit_class(u);
    io.v[1] = if class != 0 { crate::gamecpp::records::uc(class).mUnitType as i64 } else { -1 };
    let pl = crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize;
    // SAFETY: the player's record
    io.v[2] = if pl != 0 { unsafe { (*crate::gamecpp::records::pl_rts(pl)).mPlayerID as i64 } } else { -1 };
    let f = *unf(u);
    io.v[3] = f.mHitPoints as i64;
    io.v[4] = r.mTileX as i64;
    io.v[5] = r.mTileY as i64;
    io.v[7] = f.mResourceType as i64;
    io.a = f.mResourceAmount as i64;
    if io.b != 0 {
        // a complex unit: built flag and placement
        io.v[6] = cxf(u).mIsBuilt as i64;
        crate::gamecpp::gameops_direct::cx_location(u, &[io.m.as_mut_ptr() as usize as i64], &[]);
    }
}

fn ghost_unit_id(unit: *mut c_void) -> u32 {
    unit_id(unit as P)
}

/// `EEFindLoadedGhostUnit` (save 0.262 on): the unit made for the ghost of id `id` (made at the first ask, held by
/// world_save.rs until the first tick), or null.
pub fn ee_gamecpp_find_loaded_ghost_unit(id: u32) -> *mut c_void {
    let made = ee_units_world_ghost_made_find(id, ghost_unit_id);
    if !made.is_null() {
        return made;
    }
    let Some(g) = ee_units_world_ghost_find(id) else {
        return std::ptr::null_mut();
    };
    let class = {
        // SAFETY: the loading thread holds the world
        let token = crate::gamecpp::records::world_read();
        ClassView::by_index(&token, g.unit_type as usize).map_or(0, |c| c.handle() as P)
    };
    let pl = if g.player < num_players() { player(g.player as u64) } else { 0 };
    if class == 0 || pl == 0 {
        return std::ptr::null_mut();
    }
    // one reference, world_save.rs's until the first tick
    let unit = if g.is_complex {
        let cx = crate::gamecpp::gameops_direct::pw_complex_create();
        crate::gamecpp::gameops_direct::pw_cx_init_unit(cx, class, pl);
        cxf(cx).mIsBuilt = g.is_built;
        crate::gamecpp::gameops_direct::pw_cx_set_placement(cx, &GeTransformation { m: g.placement });
        cx
    } else {
        // 0.275: a simple unit, off the map as the load makes one (EEPlayer's Load: tile -10000)
        crate::gamecpp::gameops_direct::pw_unit_create(class, -10000, -10000, pl)
    };
    rts(unit).mUnitID = g.id;
    unf(unit).mHitPoints = g.hit_points;
    rts(unit).mTileX = g.tile_x;
    rts(unit).mTileY = g.tile_y;
    // a used-up simple resource keeps its tile pointer, off the tile's lists (the gather goal's ResourceAccessible
    // reads its terrain), as MoveTo sets it without adding the unit to the tile
    if !g.is_complex && map() != 0 {
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[g.tile_x as i64, g.tile_y as i64], &[]) as usize;
        rts(unit).mTile = (tile != 0).then(|| ee_sim::ids::TilePos::new(g.tile_x as u16, g.tile_y as u16));
    }
    if g.resource_type != u32::MAX {
        // 0.272
        unf(unit).mResourceType = g.resource_type;
        unf(unit).mResourceAmount = g.resource_amount;
    }
    rts(unit).mIsValid = false; // out of the world, as the dead unit was (FreeNode asserts it)
                                // the running game's handles still resolve a dead unit's id until its last reference
                                // SAFETY: the new unit's record
    crate::rts::units::ee_rts_unit_registry(rts(unit), unit as *mut c_void, true);
    ee_units_world_ghost_made(unit as *mut c_void);
    unit as *mut c_void
}

/// The ids of a player's tech tree nodes (`GetNodeIDs`), with the tree (0 for none).
fn tree_ids(pl: P) -> (P, Vec<i32>) {
    let tree = if pl != 0 { crate::tech_tree::objects::player_tree(pl) } else { 0 };
    let ids = if tree != 0 { crate::tech_tree::host::node_ids(tree) } else { Vec::new() };
    (tree, ids)
}

/// 0.282 (EESaveHasTechAllowed): per player, the sorted ids of its tech nodes that are not allowed (EETechTreeNode::
/// mIsAllowed false); they go back at the first tick, after the load's own passes.
fn save_tech_allowed(file: Pf) -> i64 {
    let players = num_players();
    let mut r = file.write_ulong(players);
    let mut p = 0;
    while p < players && r == PF_OK {
        let (tree, ids) = tree_ids(player(p as u64));
        let mut off: Vec<i32> = Vec::new();
        for &id in &ids {
            let node = crate::tech_tree::objects::get(tree, id as i32);
            if node != 0 && !crate::tech_tree::objects::allowed(node) {
                off.push(id);
            }
        }
        off.sort();
        r = file.write_ulong(off.len() as u32);
        let mut k = 0;
        while k < off.len() && r == PF_OK {
            r = file.write_long(off[k]);
            k += 1;
        }
        p += 1;
    }
    r
}

extern "C" fn apply_tech_allowed(data: usize) {
    // SAFETY: the box load_tech_allowed handed over, run once
    let lists = unsafe { Box::from_raw(data as *mut Vec<Vec<i32>>) };
    let players = num_players() as usize;
    for (p, off) in lists.iter().enumerate().take(players) {
        let (tree, ids) = tree_ids(player(p as u64));
        if tree == 0 {
            continue;
        }
        for &id in &ids {
            let node = crate::tech_tree::objects::get(tree, id as i32);
            if node != 0 {
                crate::tech_tree::objects::set_allowed(node, off.binary_search(&id).is_err());
            }
        }
    }
}

fn load_tech_allowed(file: Pf) -> i64 {
    let mut lists: Vec<Vec<i32>> = Vec::new();
    let mut players: u32 = 0;
    let mut r = file.read_ulong(&mut players);
    let mut p = 0;
    while p < players && r == PF_OK {
        let mut count: u32 = 0;
        r = file.read_ulong(&mut count);
        let mut list = Vec::new();
        let mut k = 0;
        while k < count && r == PF_OK {
            let mut id: i32 = 0;
            r = file.read_long(&mut id);
            list.push(id);
            k += 1;
        }
        list.sort();
        lists.push(list);
        p += 1;
    }
    if r != PF_OK {
        return r;
    }
    after_load(apply_tech_allowed, Box::into_raw(Box::new(lists)) as usize);
    PF_OK
}

/// 0.283 (EESaveHasTileTypes): the saved terrain types back on the map's tiles (row by row; -1 leaves a tile).
fn apply_tile_types(types: &[i32]) {
    let map = map();
    if map == 0 {
        return;
    }
    let size = map_size(map) as i32;
    if types.len() as i32 != size.wrapping_mul(size) {
        return;
    }
    for y in 0..size {
        for x in 0..size {
            let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
            let t = types[(y * size + x) as usize];
            if tile != 0 && t >= 0 {
                super::map::tile_set_terrain_type(tile, t);
            }
        }
    }
}

/// 0.283: every map tile's terrain type, row by row (y outer, x inner), as runs of a count and a type (-1: no tile).
fn save_tile_types(file: Pf) -> i64 {
    let map = map();
    let size: i32 = if map != 0 { map_size(map) as i32 } else { 0 };
    let mut r = file.write_long(size);
    let mut run: u32 = 0;
    let mut run_type: i32 = -1;
    let mut i: i32 = 0;
    while i < size * size && r == PF_OK {
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[(i % size) as i64, (i / size) as i64], &[]) as usize;
        let t: i32 = if tile != 0 { h(O::FxTileTerrainType, tile, &[]) as i32 } else { -1 };
        if run != 0 && t != run_type {
            r = file.write_ulong(run);
            if r == PF_OK {
                r = file.write_long(run_type);
            }
            run = 0;
        }
        run_type = t;
        run += 1;
        i += 1;
    }
    if run != 0 && r == PF_OK {
        r = file.write_ulong(run);
        if r == PF_OK {
            r = file.write_long(run_type);
        }
    }
    r
}

extern "C" fn apply_tile_types_at_first_tick(data: usize) {
    // SAFETY: the box load_tile_types handed over, run once
    let types = unsafe { Box::from_raw(data as *mut Vec<i32>) };
    apply_tile_types(&types);
}

fn load_tile_types(file: Pf) -> i64 {
    let mut size: i32 = 0;
    let mut r = file.read_long(&mut size);
    if r != PF_OK {
        return r;
    }
    if !(0..=0x4000).contains(&size) {
        return PF_BEYOND_END;
    }
    let total = (size * size) as usize;
    let mut types: Vec<i32> = Vec::with_capacity(total);
    while types.len() < total && r == PF_OK {
        let mut run: u32 = 0;
        let mut t: i32 = -1;
        r = file.read_ulong(&mut run);
        if r == PF_OK {
            r = file.read_long(&mut t);
        }
        if r == PF_OK && (run == 0 || run as usize > total - types.len()) {
            r = PF_BEYOND_END;
        }
        if r == PF_OK {
            types.extend(std::iter::repeat_n(t, run as usize));
        }
    }
    if r != PF_OK {
        return r;
    }
    apply_tile_types(&types);
    after_load(apply_tile_types_at_first_tick, Box::into_raw(Box::new(types)) as usize);
    PF_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_fields_mirror_the_class() {
        // +0x1c..+0x3b on the 32-bit original: 0x20 bytes from mTimeOfDay
        let l = std::mem::size_of::<u32>();
        let f = EePWorldHelperFields::default();
        let base = &f as *const _ as usize;
        assert_eq!(&f.mUsingCarbon as *const _ as usize - base, if l == 4 { 0x1f } else { 0x2f });
        assert_eq!(&f.mHerdIDCounter as *const _ as usize - base, if l == 4 { 0x18 } else { 0x28 });
    }

    #[test]
    fn the_primitives_are_player_saves() {
        assert!(is_primitive(1) && is_primitive(8) && is_primitive(98) && is_primitive(99));
        assert!(!is_primitive(9) && !is_primitive(20) && !is_primitive(96));
    }

    #[test]
    fn every_predicate_and_part_has_a_case() {
        for w in 1..=16 {
            assert!(has_op(w).is_some(), "{w}");
        }
        assert!(has_op(17).is_none());
        for p in 1..=9 {
            let ours = p == EE_UNITS_WORLD_PART_AREA_EFFECTS;
            assert!(area_effects_part(std::ptr::null_mut(), true, p).is_some() == ours, "{p}");
        }
        for p in [EE_UNITS_WORLD_PART_TECH_ALLOWED, EE_UNITS_WORLD_PART_TILE_TYPES] {
            assert!(area_effects_part(std::ptr::null_mut(), true, p).is_none());
        }
    }
}
