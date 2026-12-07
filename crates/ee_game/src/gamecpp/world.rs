//! The game world's own bodies (was EEWorld.cpp, 0x137ba3..0x13e967): the game's setup from a game state
//! (`StartGame`, `CreatePlayers`, `AddComputerPlayers`), its tear-down (`Clear`, `RemoveAllUnits`, `Reset`), the
//! replacement of a player, the queued placements and the x-sorted unit list (`PlaceQueuedUnits`, `ResortUnit`), the
//! active lists' queues, the resource users, the diplomacy and slot moves, the shared media, the time of day. Each
//! C++ call or member is a case of EEGameOps.cpp ([`super::EeGameCpp`]); EEWorld's methods forward here.
//!
//! The order of every call is the C++'s: the sight scope of the revealed map (TSGT), the load progress, the locks.

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64), literals, products and
// loops, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::approx_constant,
    clippy::neg_multiply,
    clippy::assign_op_pattern,
    clippy::needless_range_loop,
    clippy::too_many_arguments
)]
// the C++'s own tests, kept as written
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::bool_comparison, clippy::nonminimal_bool)]

use crate::gamecpp::{cpf, pobj};
use std::ffi::c_void;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPoint, GeTransformation, GeVector};
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use crate::app::game_options::EeAppOptionsFields;

use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_ALLIES};
use ee_sim::units::{player_body as pb, player_rest as pr};

use super::{h, hd, hp, pa, O, P};

/// The per-player media the world loads and unloads, in the C++'s order: the foundations 1x1, 2x2, 3x3, 6x6 and
/// the airport's, the citizen and the female citizen.
const FOUNDATION_MEDIA: [i64; 7] = [0x136, 0x132, 0x133, 0x168, 0x2cd, 0x20, 0x1e0];
/// The shared effects LoadMedia loads, in its order (UnloadMedia's order is [`UNLOAD_EFFECTS`]).
const LOAD_EFFECTS: [i64; 8] = [0xb8, 0xb9, 0xba, 0xbc, 0x56, 0x60, 0x62, 0xd2];
const UNLOAD_EFFECTS: [i64; 8] = [0xb8, 0xb9, 0xba, 0xbc, 0x60, 0x62, 0xd2, 0x56];
/// `kSoundButton1`, `kSoundButton2`.
const BUTTON_SOUNDS: [i64; 2] = [0x207, 0x208];
/// `kUnitTypePathPoint`, `kUnitTypeTownCenter`.
const UNIT_TYPE_PATH_POINT: u32 = 0xdf;
const UNIT_TYPE_TOWN_CENTER: u32 = 0x23;
/// `kSlotNone`.
const SLOT_NONE: u8 = 0xff;
/// The load progress steps (a unit-local .rdata block of the original).
const PROGRESS: [f32; 14] = [
    0.53333336, 0.56666666, 0.60000002, 0.63333333, 0.66666669, 0.69999999, 0.73333335, 0.76666665, 0.80000001,
    0.83333331, 0.86666667, 0.89999998, 0.93333334, 0.96666664,
];

// ---- the records

fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    unsafe { &mut *crate::gamecpp::records::un_rts(u) }
}

fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::un_fields(u) }
}

fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::cx_fields(cx) }
}

fn ucf<'a>(uc: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: as rts
    unsafe { &*crate::gamecpp::records::uc_fields(uc) }
}

fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record, as rts
    unsafe { &mut *crate::gamecpp::records::pl_rts(pl) }
}

fn psaved<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    // SAFETY: as prts
    unsafe { &mut *crate::gamecpp::records::pl_saved(pl) }
}

fn pfields<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    // SAFETY: as prts
    unsafe { &mut *crate::gamecpp::records::pl_fields(pl) }
}

/// The world's game options (`mGameOptions`), or the lobby's (`gGameOptions`).
fn options<'a>(w: P) -> &'a mut EeAppOptionsFields {
    // SAFETY: the world's member
    unsafe { &mut *crate::gamecpp::records::world_options_at(w) }
}

fn lobby_options<'a>() -> &'a mut EeAppOptionsFields {
    super::records::lobby_options()
}

fn state_options<'a>(st: P) -> &'a mut EeAppOptionsFields {
    super::records::state_options(st)
}

/// The world's records (`RTSWorld`'s and `EEWorld`'s plain members).
fn wrts<'a>(w: P) -> &'a mut ee_sim::records::EeRtsWorldFields {
    super::records::world_rts(w)
}

fn wf<'a>(w: P) -> &'a mut ee_sim::records::EeWorldFields {
    super::records::world(w)
}

/// The game state's record (`EEGameState`'s plain members).
fn sf<'a>(st: P) -> &'a mut ee_sim::records::EeGameStateFields {
    // SAFETY: the live game state's record (its cast), used before the next C++ call
    unsafe { &mut *crate::gamecpp::records::state_fields(st) }
}

fn num_players(w: P) -> u32 {
    wrts(w).mNumPlayers
}

/// One operation on player `pl`'s allies (`mAllies`: ee_sim player_lists.rs).
fn allies(pl: P, op: ListOp) -> u64 {
    player_op(pl as u64, EE_UNITS_LISTS_ALLIES, op)
}

fn player(w: P, i: u32) -> P {
    super::records::world_player(w, i as usize)
}

/// `SetPlayer(index, player)` (RTSWorld's, rts world.rs; its FFI is absent from a test binary).
fn set_player(w: P, index: i32, player: P) {
    // SAFETY: the live world and player
    #[cfg(not(test))]
    unsafe {
        crate::rts::world::ffi::ee_rts_world_set_player(w as *mut c_void, index, player as *mut c_void)
    };
    let _ = (w, index, player);
}

fn current(w: P) -> i32 {
    wf(w).mCurrentPlayer
}

fn media_loaded(w: P) -> bool {
    wf(w).mMediaLoaded
}

fn map(w: P) -> P {
    wrts(w).mMap as P
}

/// `gUserInterface->mRandomSeed = seed` (no interface: nothing to seed).
pub(super) fn set_ui_seed(seed: i32) {
    if let Some(ui) = crate::screens::ui_objects::ui() {
        // SAFETY: the live interface's record
        unsafe { (*ui).mRandomSeed = seed as u32 };
    }
}

/// A map's `mSize` (`RTSMap`'s record).
fn map_size(m: P) -> i32 {
    // SAFETY: the live map's record
    unsafe { (*super::map::map_rts(m)).mSize }
}

/// A map's `mU19561C` (the players its visibility words are for).
fn map_players(m: P) -> i64 {
    // SAFETY: as map_size
    unsafe { (*super::map::map_rts(m)).mU19561C as i64 }
}

fn complex(u: P) -> P {
    crate::gamecpp::records::complex_of(u)
}

fn unit_class(u: P) -> P {
    crate::gamecpp::records::unit_class(u)
}

fn next_unit(u: P) -> P {
    crate::gamecpp::records::unit_next(u)
}

fn tile_next(u: P) -> P {
    crate::gamecpp::records::unit_tile_next(u)
}

fn tile_prev(u: P) -> P {
    crate::gamecpp::records::unit_tile_prev(u)
}

/// EEPlayer's member `what` of player_rest.rs (the C++ member forwarded there).
fn player_rest(pl: P, what: u32, a: u64, b: i64, c: i64) -> i64 {
    // SAFETY: a live player of the world, on the thread that owns it
    ee_sim::units::player_rest::game::ee_units_player_rest(pl as *mut c_void, what, a, b, c)
}

/// EEPlayer's argument-less member `what` of player_body.rs.
fn player_body(pl: P, what: u32) {
    // SAFETY: as player_rest
    ee_sim::units::player_body::game::ee_units_player_body(pl as *mut c_void, what, 0, 0, 0, 0.0);
}

/// The RTS world's and player's members (rts world.rs, units.rs; the tests run no host).
#[cfg(not(test))]
mod rts {
    use super::{c_void, P};
    use crate::rts::{units::ffi as units, world::ffi as world};

    /// `RTSWorld::FlushQueuedPlacements`.
    pub fn flush_queued(w: P) {
        world::ee_rts_world_flush_queued_placements(w as *mut c_void);
    }

    /// `RTSWorld::AddUnitEntry(unit, NULL)`.
    pub fn add_unit_entry(w: P, u: P) {
        world::ee_rts_world_add_unit_entry(w as *mut c_void, u as *mut c_void, std::ptr::null_mut());
    }

    /// `RTSWorld::Clear`: the players and the map deleted.
    pub fn clear(w: P) {
        // SAFETY: the live world
        unsafe { world::ee_rts_world_clear(w as *mut c_void) };
    }

    /// `RTSWorld::Reset`.
    pub fn reset(w: P) {
        // SAFETY: the live world
        unsafe { world::ee_rts_world_reset(w as *mut c_void) };
    }

    /// `RTSWorld::SetNumPlayers`.
    pub fn set_num_players(w: P, n: u32) {
        // SAFETY: the live world
        unsafe { world::ee_rts_world_set_num_players(w as *mut c_void, n) };
    }

    /// `RTSPlayer::KillUnit(unit, false)`.
    pub fn kill_unit(pl: P, u: P) {
        units::ee_rts_player_kill_unit(pl as *mut c_void, u as *mut c_void, false);
    }

    /// `RTSPlayer::RemoveKilledUnits`.
    pub fn remove_killed(pl: P) {
        units::ee_rts_player_remove_killed_units(pl as *mut c_void);
    }

    /// `EEPlayer::ReleasePendingUnits`.
    pub fn release_pending(pl: P) {
        units::player_calls::release_pending(pl as usize);
    }
}

#[cfg(test)]
mod rts {
    use super::P;
    pub fn flush_queued(_: P) {
        panic!("no host in the tests")
    }
    pub fn add_unit_entry(_: P, _: P) {
        panic!("no host in the tests")
    }
    pub fn clear(_: P) {
        panic!("no host in the tests")
    }
    pub fn reset(_: P) {
        panic!("no host in the tests")
    }
    pub fn set_num_players(_: P, _: u32) {
        panic!("no host in the tests")
    }
    pub fn kill_unit(_: P, _: P) {
        panic!("no host in the tests")
    }
    pub fn remove_killed(_: P) {
        panic!("no host in the tests")
    }
    pub fn release_pending(_: P) {
        panic!("no host in the tests")
    }
}

use rts::{add_unit_entry as rts_add_unit_entry, kill_unit as rts_kill_unit, release_pending as rts_release_pending};
pub(crate) use rts::{flush_queued as rts_flush_queued, remove_killed as rts_remove_killed};

/// EEWorld::RemovePlayerFromTeams.
fn remove_from_teams(w: P, id: u32) {
    // SAFETY: the live world
    unsafe { super::teams::ee_gamecpp_world_teams_remove(w as *mut c_void, id as u32) };
}

fn progress(step: usize) {
    crate::screens::ui_objects::ui_set_load_progress(PROGRESS[step - 16]);
}

fn load_foundations(pl: P) {
    for t in FOUNDATION_MEDIA {
        h(O::PlUpgradeLoadMedia, pl, &[t, 0x7f]);
    }
}

fn unload_foundations(pl: P) {
    for t in FOUNDATION_MEDIA {
        h(O::PlUpgradeUnloadMedia, pl, &[t]);
    }
}

/// A player's units killed and removed (the old player of ReplacePlayer, RemoveAllUnits').
fn kill_units(pl: P) {
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        let next = next_unit(u);
        let cx = complex(u);
        if cx != 0 {
            ee_sim::units::u12a_small::clear_collision_state(super::records::cx(cx));
        }
        crate::gamecpp::gameops_direct::un_kill(u, &[0, 0, 0], &[]);
        rts_kill_unit(pl, u);
        u = next;
    }
    rts_remove_killed(pl);
    rts_release_pending(pl);
}

/// The queued placements' units dereferenced and the queue emptied.
fn drop_queued() {
    for (u, _) in crate::rts::world::take_queued() {
        super::app_direct::unit_dereference(u as P);
    }
}

/// The player's units' media and, for a built land building, its class's buttons.
fn load_unit_media(pl: P, button_player_of_unit: bool) {
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        crate::gamecpp::sim_calls::unit_call(
            ee_sim::units::unit_calls::EE_UNITS_VC_LOAD_MEDIA,
            u,
            i64::from(h(O::UnIsFoundation, u, &[]) != 0),
        );
        let class = unit_class(u);
        if crate::gamecpp::gameops_direct::uc_is_land_building(class, &[], &[]) != 0 && cf(complex(u)).mIsBuilt == true
        {
            let owner = if button_player_of_unit {
                crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize
            } else {
                pl
            };
            h(O::PlLoadButtons, owner, &[ucf(unit_class(u)).mUnitType as i64]);
        }
        u = next_unit(u);
    }
}

// ---- EEWorld

/// The ctor's members (the world layout registered first; the ghost lock made; the statistics reset).
pub fn ee_gamecpp_world_init(w: *mut c_void) {
    super::unit_ai_host::register_goal_host();
    let w = w as P;
    #[cfg(not(test))]
    super::unit_objs::world_record_bases_check();
    super::fx_world::register_gfx_layout();
    wf(w).mWindYaw = 0.0;
    wf(w).mEffectManager = core::ptr::null_mut();
    wf(w).mUB80 = 0;
    wf(w).mEnvironmentManager = core::ptr::null_mut();
    wf(w).mCalamityHelper = core::ptr::null_mut();
    ee_gamecpp_world_set_time_of_day(w as *mut std::ffi::c_void, 0.35);
    crate::gamecpp::app_direct::ghost_lock_create(w);
    for i in 0..10 {
        wf(w).mUB30[i] = 1;
    }
    wf(w).mSavedGameSpeed = 0.0;
    wf(w).mUB58 = 2;
    wf(w).mCurrentPlayer = 0;
    wf(w).mNumberOfWondersToWin = 1;
    wf(w).mInfluenceTable = core::ptr::null_mut();
    wf(w).mScenarioManager = core::ptr::null_mut();
    wf(w).mGameScreenActive = false;
    wf(w).mMaxPlayers = 3;
    wf(w).mLoadingSavedGame = false;
    wf(w).mUnitImprovementsAllowed = true;
    wf(w).mCheatsEnabled = true;
    wf(w).mTeamsLocked = false;
    wf(w).mTownIDCounter = 0;
    wf(w).mHerdIDCounter = 0;
    wf(w).mClearing = false;
    wf(w).mStartTime = 0;
    wf(w).mLagStatus = 0;
    wf(w).mLoadingPlayerMedia = false;
    wf(w).mUserPaused = false;
    wf(w).mUsingCarbon = false;
    wf(w).mInCinematic = false;
    wf(w).mShowCollisionSpheres = false;
    wf(w).mBB9D = true;
    wf(w).mMediaLoaded = false;
    wf(w).mCollisionDetectionFlags = 15;
    wf(w).mExecutingLocalSelection = false;
    super::stats_history::with(|s| s.reset());
}

/// `gWorld.Clear()` (game core 24: was the hosts' `WorldClear` cases).
pub fn clear_g_world() {
    ee_gamecpp_world_clear(super::global_objects::gWorld.as_mut_ptr().cast());
}

/// EEWorld::Clear: tears down the current game (the end statistics, the media, every unit, ghost, effect, calamity
/// and manager, the minimap and active lists; campaign games back to the campaign screen).
pub fn ee_gamecpp_world_clear(w: *mut c_void) {
    let w = w as P;
    wf(w).mClearing = true;
    // ids resolve to the old world's units while it is torn down (a reload has loaded its units already)
    ee_sim::units::ffi::ee_units_world_clearing(true);
    if !ee_base::util::system::ee_util_shutdown_in_progress() && map(w) != 0 {
        super::world_stats::ee_gamecpp_world_record_statistics(w);
        h(O::PickerLock, 0, &[]);
        crate::gamecpp::sim_calls::picker_reset();
        h(O::PickerUnlock, 0, &[]);
    }
    if crate::gamecpp::globals::have!(gUIManager) && hp(O::UiEditorForm, 0, &[]) != 0 {
        h(O::UiEditorClearSelection, 0, &[]);
    }
    if h(O::WCampaignNameLength, w, &[]) > 0 && options(w).mCampaignChecksum > 0 && !wf(w).mLoadingSavedGame {
        super::startup::ee_gamecpp_startup_data_paths();
    }
    ee_gamecpp_world_unload_media(w as *mut c_void);
    crate::gamecpp::app_direct::ghost_lock(w, true);
    ee_gamecpp_world_clear_ghosts(w as *mut c_void);
    crate::gamecpp::app_direct::ghost_lock(w, false);
    let env = wf(w).mEnvironmentManager as P;
    if env != 0 {
        super::weather::ee_gamecpp_env_set_enabled(env as *mut c_void, false);
        h(O::WDeleteEnvironment, w, &[]);
        wf(w).mEnvironmentManager = core::ptr::null_mut();
    }
    super::app_direct::path_manager_call(4);
    let effects = wf(w).mEffectManager as P;
    if effects != 0 {
        super::app_direct::clear_effects(effects);
    }
    ee_gamecpp_world_remove_all_units(w as *mut c_void);
    crate::gamecpp::sim_calls::ae_clear(true);
    h(O::WDeleteScenario, w, &[]);
    wf(w).mScenarioManager = core::ptr::null_mut();
    ee_sim::app::teams_ffi::ee_app_teams_clear();
    if super::calamity_objects::calamity_manager() != 0 {
        super::calamity_objects::ee_gamecpp_calamity_destroy_all(
            super::calamity_objects::calamity_manager() as *mut c_void
        );
    }
    let n = num_players(w);
    for i in 1..n {
        let pi = player(w, i);
        if pi == 0 || !((pfields(pi).mHackUnitClass as u64) < crate::tech_tree::objects::class_count() as u64) {
            continue;
        }
        for j in 1..n {
            let pj = player(w, j);
            if pj != 0 {
                let hack = pfields(player(w, i)).mHackUnitClass as i64;
                h(O::PlUnloadClassMedia, pj, &[hack]);
                let hack = pfields(player(w, i)).mHackUnitClass as i64;
                h(O::PlUnloadClassButtons, pj, &[hack]);
            }
        }
        pfields(player(w, i)).mHackUnitClass = 0xffff_ffff; // kNoUnitClass
    }
    rts::clear(w);
    if crate::gamecpp::globals::have!(gUserInterface) {
        h(O::UiPostUpdateBackground, 0, &[]);
    }
    super::startup::ee_gamecpp_startup_stop_sounds();
    h(O::MiniMapDelete, 0, &[]);
    super::globals::set!(gMiniMap, core::ptr::null_mut());
    super::app_direct::path_manager_call(2);
    crate::gamecpp::globals::set!(gLocalPlayerOut, false);
    active_clear();
    ee_sim::units::patrol_group::reset_ids();
    super::globals::set!(gCollisionDetectionUnit, 2000);
    super::persist_parts::delete_calamities(wf(w).mCalamityHelper as P);
    wf(w).mCalamityHelper = core::ptr::null_mut();
    h(O::WDeleteInfluence, w, &[]);
    wf(w).mInfluenceTable = core::ptr::null_mut();
    wf(w).mLagStatus = 0;
    if crate::gamecpp::globals::have!(gSoundManager) {
        h(O::SoundSetMuted, 0, &[0]);
    }
    if crate::gamecpp::globals::have!(gWonNet) {
        crate::gamecpp::sim_calls::won_call(ee_won_lobby::wonnet::EeWonNetCall::ClearGameList);
    }
    crate::screens::civ_whole::free_editable();
    ee_sim::units::ffi::ee_units_world_clearing(false);
    wf(w).mClearing = false;
}

/// EEWorld::RestartUnits (`on`) and RefreshUnits: every unit's sight on (off), the local player's terrain refreshed.
pub fn ee_gamecpp_world_sight_all(w: *mut c_void, on: bool) {
    let w = w as P;
    let mut u = super::app_direct::world_first_unit(w);
    while u != 0 {
        crate::gamecpp::sim_calls::unit_call(
            if on {
                ee_sim::units::unit_calls::EE_UNITS_VC_SIGHT_ON_HERE
            } else {
                ee_sim::units::unit_calls::EE_UNITS_VC_SIGHT_OFF_HERE
            },
            u,
            0,
        );
        u = tile_next(u);
    }
    player_body(super::records::world_current_player(w), pb::EE_UNITS_PLAYER_DO_REFRESH_TERRAIN);
}

/// EEWorld::ReplacePlayer: a human player copied from the player by a save and load replaces it; the old player's
/// units killed, its alliances, pending units and media moved to the copy.
pub fn ee_gamecpp_world_replace_player(w: *mut c_void, index: u32, major: u32, minor: u32, m: *mut c_void) {
    let w = w as P;
    let file = hp(O::MemFileNew, 0, &[1000, 1, 1]);
    let old = player(w, index);
    rts_flush_queued(w);
    let new = super::player_alloc::new(super::player_alloc::NewKind::Human, 0, 0);
    super::player_hosts::player_save(old, major as u32, minor as u32, file);
    h(O::MemFileRewind, file, &[]);
    super::player_hosts::player_load(new, major as u32, minor as u32, file);
    kill_units(old);
    drop_queued();
    for i in 0..num_players(w) {
        if old != player(w, i) {
            let mut j = 0;
            while j < allies(player(w, i), ListOp::Len) {
                if allies(player(w, i), ListOp::At(j as usize)) as P != old {
                    j += 1;
                    continue;
                }
                player_rest(player(w, i), pr::EE_UNITS_PLAYER_REST_REMOVE_ALLY, old as u64, 0, 0);
                allies(player(w, i), ListOp::Add(new as u64));
                j += 1;
            }
        } else {
            let mut j = 0;
            while j < allies(player(w, i), ListOp::Len) {
                let ally = allies(old, ListOp::At(j as usize));
                allies(new, ListOp::Add(ally));
                j += 1;
            }
        }
    }
    if !media_loaded(w) && prts(old).mPlayerID > 0 {
        unload_foundations(old);
    }
    set_player(w, index as i32, new);
    let tech = crate::tech_tree::objects::player_tree(new);
    crate::tech_tree::load::ee_gamecpp_tech_set_player(tech as *mut std::ffi::c_void, new as *mut std::ffi::c_void);
    let mut k: i64 = 0;
    while k < super::app_direct::num_pending(new) {
        let u = direct::pending_unit(new, k);
        direct::update_tile(u, m as P);
        rts_add_unit_entry(w, u);
        k += 1;
    }
    rts_release_pending(new);
    h(O::TechApplySaved, tech, &[]);
    if !media_loaded(w) && prts(new).mPlayerID > 0 {
        load_foundations(new);
    }
    load_unit_media(new, true);
    // SAFETY: the new live player
    ee_sim::units::player_kind::ee_units_player_repair_pointers(new as *mut c_void, major as u32, minor as u32);
    h(O::MemFileDelete, file, &[]);
}

/// EEWorld::RemoveAllUnits: every player's units (pending ones included) killed and removed, the queued placements
/// dropped, the unit list emptied.
pub fn ee_gamecpp_world_remove_all_units(w: *mut c_void) {
    let w = w as P;
    let mut was_clear = false;
    if !wf(w).mClearing {
        wf(w).mClearing = true;
        was_clear = true;
    }
    let count = num_players(w);
    for n in 0..count {
        let pl = player(w, n);
        if pl == 0 {
            continue;
        }
        h(O::PlAddPendingUnits, pl, &[0, 1]);
        kill_units(pl);
    }
    drop_queued();
    super::app_direct::world_set_first_unit(w, 0);
    if was_clear {
        wf(w).mClearing = false;
    }
}

/// EEWorld::ClearGhostUnits: every ghost unit deleted, under the ghost lock.
pub fn ee_gamecpp_world_clear_ghosts(w: *mut c_void) {
    let w = w as P;
    crate::gamecpp::app_direct::ghost_lock(w, true);
    loop {
        let ghost = ee_sim::app::ghosts::ee_app_ghost_pop() as P;
        if ghost == 0 {
            break;
        }
        h(O::GhostDelete, ghost, &[]);
    }
    crate::gamecpp::app_direct::ghost_lock(w, false);
}

/// EEWorld::SetDiplomaticStance: the stance; the teams joined when the alliance becomes mutual, split when a mutual
/// alliance ends.
pub fn ee_gamecpp_world_set_stance(w: *mut c_void, id: u32, other: i32, stance: i32) {
    let w = w as P;
    let pl = player(w, id);
    let ot = player(w, other as u32);
    let was_allied = psaved(pl).mEnemies[other as usize] == 0;
    super::app_direct::set_stance(pl, ot, stance as i64 as i32 as u32, map(w) != 0);
    if stance == 0 {
        if !was_allied && psaved(ot).mEnemies[id as usize] == 0 {
            unsafe { super::teams::ee_gamecpp_world_teams_ally(w as *mut c_void, id as u32, other as u32) };
        }
    } else if was_allied && psaved(ot).mEnemies[id as usize] == 0 {
        unsafe { super::teams::ee_gamecpp_world_teams_break(w as *mut c_void, id as u32, other as u32) };
    }
}

/// EEWorld::RebuildTeams' stances after the teams: Gaia and every player at war with each other.
pub fn ee_gamecpp_world_gaia_stances(w: *mut c_void) {
    let w = w as P;
    let gaia = player(w, 0);
    for k in 1..num_players(w) {
        super::app_direct::set_stance(gaia, player(w, k), 1, map(w) != 0);
    }
    for m in 1..num_players(w) {
        if player(w, m) != 0 {
            super::app_direct::set_stance(player(w, m), player(w, 0), 1, map(w) != 0);
        }
    }
}

/// EEWorld::DumpMedia: every loaded medium to the file (the leaks too when asked).
pub fn ee_gamecpp_world_dump_media(w: *mut c_void, file: *mut c_void, leaks: bool) {
    let (w, file) = (w as P, file as P);
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            player_rest(player(w, i), pr::EE_UNITS_PLAYER_REST_DUMP_MEDIA, file as u64, 0, 0);
        }
        h(O::DumpBlankLines, file, &[]);
    }
    crate::preload_media::dump_effect_ids(file);
    crate::preload_media::dump_graphic_objects(file);
    crate::preload_media::dump_sounds(file);
    super::db_media::ee_gamecpp_db_button_dump(file as *mut c_void);
    super::db_media::ee_gamecpp_db_terrain_dump(file as *mut c_void);
    super::app_direct::dump_textures_and_models(file);
    if leaks == true {
        // EEDumpLeakedUnits(file) (ee_sim cu_small.rs; units round 21: was EEComplexUnit.cpp's)
        // SAFETY: the dump's open file spec
        ee_sim::units::cu_small::game::ee_units_cu_small(
            ee_sim::units::cu_small::EE_UNITS_CU_S_DO_DUMP_LEAKED,
            std::ptr::null_mut(),
            file as *mut std::ffi::c_void,
            0,
        );
        h(O::DumpLeakTitle, file, &[]);
    }
}

/// EEWorld::RemovePlayerFromGame: the player out of the game (out, off its teams, the map revealed but for a lost
/// scenario, its end time, any cinematic ended; the local player's minimap redrawn).
/// The legacy harness's --no-human-defeat guard breaks at its entry (tools/harness/no_human_defeat.py OUT_SYMBOL).
#[inline(never)]
pub fn ee_gamecpp_world_remove_player(w: *mut c_void, won: bool, id: u32) {
    let w = w as P;
    // TEST ONLY: the headless simulation keeps the idle local human in (platform/PlatSim.h; --no-human-defeat)
    use ee_base::plat_core::sim::{gPlatSimNoHumanDefeat, gPlatSimNoHumanDefeatHits};
    if gPlatSimNoHumanDefeat.get() != 0 && !won && id as i32 == current(w) {
        gPlatSimNoHumanDefeatHits.set(gPlatSimNoHumanDefeatHits.get().wrapping_add(1));
        return;
    }
    let pl = player(w, id);
    ee_gamecpp_world_mark_out(w as *mut c_void, id);
    remove_from_teams(w, id);
    if !options(w).mIsScenarioGame || won == true {
        prts(pl).mSeesAll = true;
    }
    // the statistics' end time (`mSavedGroups.mEndTime = gPhysics->mGameTime`: its record at its address)
    let statistics = ee_sim::units::player_objects::statistics_of(pl as u64);
    // SAFETY: a read of the world's physics, and the player's live statistics
    unsafe {
        let t = ee_sim::world::WorldRead::begin();
        let now = ee_sim::world::WorldView::global(&t).map_or(0, |w| w.game_time());
        (*statistics).mEndTime = now as i32 as u32;
    }
    direct::scenario_round(ee_sim::scenario::entry::EE_SCENARIO_MN_END_CINEMATIC);
    if pl == player(w, current(w) as u32) {
        super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap));
        crate::gamecpp::globals::set!(gLocalPlayerOut, true);
    }
}

/// EEWorld::AddComputerPlayers: the empty slots after the state's players filled with computer players in unused
/// colours and 999,999 of each resource (the scenario editor), their foundation media loaded.
pub fn ee_gamecpp_world_add_computers(w: *mut c_void, _st: *mut c_void) {
    let w = w as P;
    let name = hp(O::StrNew, 0, &[]);
    let mut used = [false; 17];
    let mut i: u32 = 0;
    while (i as usize) < super::state::players_len() {
        for c in 0..=16usize {
            if h(O::PlColorIsPlayerColor, player(w, i), &[c as i64]) != 0 {
                used[c] = true;
                break;
            }
        }
        i += 1;
    }
    let mut i = super::state::players_len() as u32;
    while i <= 16 {
        if player(w, i) != 0 {
            i += 1;
            continue;
        }
        h(O::StrComputerName, name, &[]);
        let pl = super::player_alloc::new(super::player_alloc::NewKind::Computer, name, i as u32);
        for c in 0..=16usize {
            if used[c] {
                continue;
            }
            h(O::PlSetPlayerColor, pl, &[c as i64]);
            used[c] = true;
            break;
        }
        player_rest(pl, pr::EE_UNITS_PLAYER_REST_SET_ALL_RESOURCES, 0, 999999, 0);
        set_player(w, i as i32, pl);
        if media_loaded(w) || i == 0 {
            i += 1;
            continue;
        }
        load_foundations(pl);
        i += 1;
    }
    h(O::StrFree, name, &[]);
}

/// The computer players' AI from the game options' engine choices: a scenario's, a campaign's or the scenario editor's
/// seats play the choice the game options hold (the editor's player tab writes it there), resolved from the seed and
/// the slot when it asks for Random. A saved game keeps the AI of its own loaded state; every other seat starts its
/// AI fresh (a scenario file can carry the state of the editor's previous test).
pub(crate) fn apply_engines(w: P) {
    let load_type = options(w).mLoadType;
    if load_type != 1 && load_type != 3 && load_type != 4 {
        return;
    }
    let seed = super::records::user_interface().mRandomSeed as u64;
    let opt = crate::gamecpp::records::world_options_ptr(w);
    for i in 1..num_players(w) {
        let pl = player(w, i);
        if pl == 0 {
            continue;
        }
        let cp = pobj(pl).mComputerPlayer.raw();
        if cp == 0 {
            continue;
        }
        // the options' slot is the seat's player id less one (the editor's player rows and the lobby use it so)
        let id = prts(pl).mPlayerID as u64;
        if id == 0 || id > 16 {
            continue;
        }
        let slot = hp(O::OptPlayer, opt, &[(id - 1) as i64]);
        // SAFETY: a live game options slot
        let choice = unsafe { (*super::records::opt_player_fields(slot)).mEngine };
        let picked = crate::cp_engine::ee_cp_engine_resolve(choice as u64, seed, id - 1, id);
        crate::ai_host::engine_set_fresh(cp as *mut c_void, picked);
    }
}

/// The teams of the state (StartGame's), or the teams rebuilt.
fn start_teams(w: P) {
    if super::teams::state_to_world() > 0 {
        let mut i = num_players(w);
        while i <= 16 {
            if player(w, i) == 0 {
                remove_from_teams(w, i);
            }
            i += 1;
        }
    } else {
        unsafe { super::teams::ee_gamecpp_world_teams_rebuild(w as *mut c_void, num_players(w) as u32) };
    }
}

/// EEWorld::StartGame: the world set up from a game state (map, players, teams, local player, camera, sight,
/// minimap, calamities, music, media), the load progress reported; in multiplayer the local player found by name.
pub fn ee_gamecpp_world_start_game(w: *mut c_void, st: *mut c_void, locked: bool) {
    let (w, st) = (w as P, st as P);
    let progress_obj = hp(O::CampaignProgressNew, 0, &[]);
    let mut local: u32 = 0;
    let loaded = sf(st).mIsLoadedGame;
    let mut moved = false;
    if !locked {
        crate::gamecpp::app_direct::world_write_lock(w, true);
    }
    super::stats_history::with(|s| s.reset());
    // SAFETY: the state's lock, made by its constructor
    unsafe { ee_base::ts::ee_ts_lock_read(sf(st).mLock as *const ee_base::ts::EeTsLock) };
    crate::screens::ui_objects::ui_set_load_progress(0.5);
    h(O::WCopyGameOptions, w, &[]);
    crate::gamecpp::globals::set!(gSightUpdatesEnabled, false);
    set_ui_seed(sf(st).mRandomSeed);
    h(O::WSetMap, w, &[pa(sf(st).mMap as P)]);
    h(O::GraphicsReleaseScene, 0, &[]);
    h(O::WSetEffectManager, w, &[pa(sf(st).mEffectManager as P)]);
    if sf(st).mInScenarioEditor == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, 17);
    } else {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, super::state::players_len() as u32);
    }
    progress(16);
    wf(w).mInCinematic = false;
    wf(w).mSavedGameSpeed = 0.0;
    wf(w).mMaxPlayers = sf(st).mNumPlayersMade;
    wf(w).mTownIDCounter = sf(st).mTownIDCounter;
    wf(w).mHerdIDCounter = sf(st).mHerdIDCounter as u16;
    crate::gamecpp::globals::set!(gHerdUnreadValue, 0);
    h(O::WCreateInfluenceTable, w, &[pa(map(w))]);
    progress(17);
    if crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::NumHumanPlayers) > 1 {
        let won = crate::gamecpp::globals::have!(gWonNet);
        let mut i: u32 = 0;
        while (i as usize) < super::state::players_len() {
            if h(O::StPlayerIsLocalName, super::state::player(i as usize), &[won as i64]) == 0 {
                i += 1;
                continue;
            }
            local = i;
            if sf(st).mLocalPlayer != i as i32 {
                moved = true;
            }
            break;
        }
    } else {
        local = sf(st).mLocalPlayer as u32;
    }
    wf(w).mCurrentPlayer = local as i32;
    crate::gamecpp::net::global().set(ee_net::net::ffi_comms::EeNetCommsField::PlayerNumber, local as u32);
    ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, true, state_options(st).mUnitLimit as u32);
    progress(18);
    super::app_direct::continents_clear(map(w));
    // port (save version 0.263): a loaded game's continent manager is the saved one (made in place of BuildRegions,
    // below)
    let saved_regions = loaded && ee_sim::astar::cm_file::ee_astar_cm_regions_pending();
    progress(19);
    h(O::WCreateMiniMap, w, &[pa(st)]);
    progress(20);
    wf(w).mUsingCarbon = sf(st).mUsingCarbon;
    ee_sim::ai::next_game::trace::ee_ai_new_game(); // the computer players' per-game statics cleared
    ee_gamecpp_world_create_players(w as *mut c_void, st as *mut c_void);
    progress(21);
    if sf(st).mInScenarioEditor == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, 17);
    } else {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, super::state::players_len() as u32);
    }
    for i in 0..num_players(w) {
        crate::civilization::ee_gamecpp_civ_apply_deferred(
            ee_sim::units::player_objects::civilization_of(player(w, i) as u64) as *mut c_void,
            player(w, i) as *mut c_void,
        );
    }
    // a scenario's, a campaign's or the scenario editor's seats play the AI the game options name
    apply_engines(w);
    ee_sim::ai::next_game::schedule::ee_ai_collect_computer_players();
    progress(22);
    start_teams(w);
    wf(w).mNumberOfWondersToWin = state_options(st).mWondersForVictory;
    wf(w).mVictoryEnabled = state_options(st).mVictory;
    ee_gamecpp_world_set_time_of_day(w as *mut std::ffi::c_void, sf(st).mTimeOfDay);
    super::app_direct::set_game_speed(w, sf(st).mGameSpeed);
    let observer = prts(super::records::world_current_player(w)).mObserverMode;
    crate::gamecpp::globals::set!(gLocalPlayerOut, observer);
    // the owning setters (SetScenarioManager 0x13a237, SetEnvironmentManager 0x13c1e3): the old one deleted
    h(O::WDeleteScenario, w, &[]);
    wf(w).mScenarioManager = sf(st).mScenarioManager as *mut _;
    h(O::WDeleteEnvironment, w, &[]);
    wf(w).mEnvironmentManager = sf(st).mEnvironmentManager as *mut _;
    wf(w).mTeamsLocked = state_options(st).mLockTeams;
    wf(w).mUnitImprovementsAllowed = sf(st).mUnitImprovementsAllowed;
    wf(w).mCheatsEnabled = state_options(st).mCheatCodes;
    super::camera_io::clear_unit_b();
    super::camera_io::clear_unit_a();
    super::camera_io::reset_path();
    super::camera_io::set_zoom(1.0);
    if moved == true {
        let width = map_size(map(w));
        let height = map_size(map(w));
        let center = Ge3DPoint::new(width as f32 * 0.5, height as f32 * 0.5, 0.0);
        super::camera_io::set_location(&center, true, true);
    } else {
        // SAFETY: the state's record
        let center = unsafe { (*super::records::state_fields(st)).mMapCenter };
        super::camera_io::set_location(&center, false, true);
    }
    super::camera_io::set_changed();
    super::state::ee_gamecpp_state_repair_restorables(st as *mut std::ffi::c_void);
    progress(23);
    crate::gamecpp::globals::set!(gSightUpdatesEnabled, true);
    if loaded {
        h(O::ReportGameLoaded, st, &[]);
    } else {
        super::utilities::ee_gamecpp_report_load_failure(c"Game initialized.".as_ptr(), false, std::ptr::null_mut());
    }
    if num_players(w) as i64 != map_players(map(w)) {
        super::map::ee_gamecpp_map_set_player_count(map(w) as *mut std::ffi::c_void, num_players(w) as u32);
    }
    super::minimap::set_viewer(player(w, current(w) as u32));
    if sf(st).mRevealMap == true {
        let scope = hp(O::SightRevealScopeNew, 0, &[]); // TSGT (TEST ONLY)
        let mut y: i32 = 0;
        while (y as i64) < map_size(map(w)) as i64 {
            let mut x: i32 = 0;
            while (x as i64) < map_size(map(w)) as i64 {
                let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
                if tile == 0 {
                    x += 1;
                    continue;
                }
                super::app_direct::mesh_reference_tile(x, y, false);
                super::app_direct::mesh_reference_tile(x, y, true);
                for p in 1..num_players(w) {
                    use ee_sim::units::tile_sight_host as ts;
                    let pl = player(w, p) as u64;
                    ts::ee_units_tile_sight_player(
                        w as u64,
                        ts::EE_UNITS_SIGHT_PLAYER_ADD_OWN,
                        1,
                        0,
                        pl,
                        tile as u64,
                        x as i64,
                        y as i64,
                    );
                    ts::ee_units_tile_sight_player(
                        w as u64,
                        ts::EE_UNITS_SIGHT_PLAYER_REMOVE_OWN,
                        0,
                        0,
                        pl,
                        tile as u64,
                        -1,
                        -1,
                    );
                }
                x += 1;
            }
            y += 1;
        }
        h(O::SightScopeDelete, scope, &[]);
    }
    super::minimap::ee_gamecpp_minimap_redraw_all(super::globals::get!(gMiniMap));
    super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap));
    super::minimap::ee_gamecpp_minimap_refresh(super::globals::get!(gMiniMap));
    ee_gamecpp_world_sight_all(w as *mut c_void, true);
    super::minimap::ee_gamecpp_minimap_redraw_all(super::globals::get!(gMiniMap));
    super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap));
    super::minimap::ee_gamecpp_minimap_refresh(super::globals::get!(gMiniMap));
    progress(24);
    if saved_regions {
        super::app_direct::continents_restore(); // port (0.263): the saved regions (it builds them itself if it cannot read them)
    } else {
        super::app_direct::continents_build_regions(map(w));
    }
    super::app_direct::path_manager_call(2);
    progress(25);
    if (wf(w).mEnvironmentManager as P) != 0 {
        let enabled = super::records::settings().mDisplayWeatherEffects && !super::cheats::multiplayer_session();
        super::weather::ee_gamecpp_env_set_enabled(wf(w).mEnvironmentManager as *mut c_void, enabled);
    }
    set_calamity_helper(w, sf(st).mCalamityHelper as P);
    if let Some(list) = super::persist_parts::pch(wf(w).mCalamityHelper as P).calamities() {
        // SAFETY: the live state's versions
        let (major, minor) = unsafe {
            let v = &*super::records::state_fields(st);
            (v.mMajorVersion as u32, v.mMinorVersion as u32)
        };
        super::calamity_objects::calamity_restore(major, minor, list);
    }
    progress(26);
    // SAFETY: as above
    unsafe { ee_base::ts::ee_ts_lock_read_unlock(sf(st).mLock as *const ee_base::ts::EeTsLock) };
    h(O::MusicSetIntensity, 0, &[1]);
    h(O::MusicStart, 0, &[]);
    super::ambient_io::game_set_enabled_by_preference();
    super::ambient_io::game_restart();
    h(O::GraphicsReleaseScene, 0, &[]);
    h(O::GraphicsInitialiseScene, 0, &[]);
    h(O::PickerLock, 0, &[]);
    crate::gamecpp::sim_calls::picker_reset();
    h(O::PickerUnlock, 0, &[]);
    super::minimap::ee_gamecpp_minimap_refresh(super::globals::get!(gMiniMap));
    super::app_direct::path_manager_call(5);
    progress(27);
    for i in 1..num_players(w) {
        let pl =
            super::records::world_player(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize, i as usize);
        if pl == 0 {
            continue;
        }
        let cp = pobj(pl).mComputerPlayer.raw();
        if cp != 0 {
            // SAFETY: a live computer player
            ee_sim::cp::player_game::ee_cp_pl_refresh_resource_centers(cp as u64);
        } else {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_refresh_town_groups(pl as *mut c_void);
        }
    }
    let physics = crate::gamecpp::records::g_physics_saved();
    physics.mGameStarted = true;
    physics.mAutoSaveClock = 0;
    if sf(st).mMajorVersion == 0 && sf(st).mMinorVersion <= 0x98 {
        for i in 1..num_players(w) {
            h(O::WOptionsPlayerColorFix, w, &[i as i64]);
        }
    }
    if h(O::LobbyCampaignNameLength, 0, &[]) > 0 && lobby_options().mCampaignChecksum > 0 {
        h(O::CampaignRestoreCivilization, progress_obj, &[pa(st)]);
    }
    let civ_name = hp(O::StrNew, 0, &[]);
    let lobby = super::records::lobby_options_ptr() as *mut std::ffi::c_void;
    if super::options::ee_gamecpp_options_campaign_map_name(lobby, civ_name as *mut std::ffi::c_void) {
        h(O::PlCivSetName, super::records::world_current_player(w), &[pa(civ_name)]);
    }
    let load_type = state_options(st).mLoadType;
    if load_type == 0 || load_type == 3 {
        #[cfg(not(test))]
        crate::screens::chat_log_ffi::ee_screens_chat_log_clear();
    }
    ee_gamecpp_world_load_media(w as *mut c_void);
    progress(28);
    if (crate::gamecpp::records::ui_manager().mInScenarioEditor as i64) == 0 {
        super::app_direct::scenario_prepare();
    }
    direct::scenario_round(ee_sim::scenario::entry::EE_SCENARIO_MN_APPLY_PENDING);
    progress(29);
    ee_gamecpp_world_rebuild_active(w as *mut c_void);
    if (crate::gamecpp::records::ui_manager().mInScenarioEditor as i64) == 1 && wf(w).mGameScreenActive == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, sf(st).mNumPlayersMade as u32);
    }
    if sf(st).mIsLoadedGame == true {
        ee_gamecpp_world_notify_loaded(w as *mut c_void, sf(st).mMajorVersion as u32, sf(st).mMinorVersion);
    }
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            // SAFETY: a live player of the world
            ee_sim::units::player_native::restart_towns(player(w, i) as u64);
            player_body(player(w, i), pb::EE_UNITS_PLAYER_DO_RESTORE_PATROLS);
        }
    }
    wf(w).mLoadingPlayerMedia = true;
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            player_body(player(w, i), pb::EE_UNITS_PLAYER_DO_KILL_STRANDED);
        }
    }
    wf(w).mLoadingPlayerMedia = false;
    direct::update_land_continents();
    wf(w).mUserPaused = false;
    wf(w).mLagStatus = 0;
    if !locked {
        crate::gamecpp::app_direct::world_write_lock(w, false);
    }
    h(O::StrFree, civ_name, &[]);
    h(O::CampaignProgressDelete, progress_obj, &[]);
}

/// EEWorld::CreatePlayers: the game state's players installed (their pending units placed, tech trees, map
/// restrictions and variant hit points applied, media loaded); a loaded game's pointers repaired and flagged computer
/// players replaced.
pub fn ee_gamecpp_world_create_players(w: *mut c_void, st: *mut c_void) {
    let (w, st) = (w as P, st as P);
    let loaded = sf(st).mIsLoadedGame;
    let major = sf(st).mMajorVersion as i64;
    let minor = sf(st).mMinorVersion as i64;
    let mut i: i64 = 0;
    while (i as usize) < super::state::players_len() {
        let pl = super::state::player(i as usize);
        set_player(w, i as i32, pl);
        let tree = crate::tech_tree::objects::player_tree(pl);
        crate::tech_tree::load::ee_gamecpp_tech_set_player(tree as *mut std::ffi::c_void, pl as *mut std::ffi::c_void);
        if !crate::tech_tree::objects::is_loaded(tree) {
            let o = state_options(st);
            let (start, end) = (o.mEpochStart as i64, o.mEpochEnd as i64);
            crate::tech_tree::objects::tree_walk(
                tree,
                ee_sim::tech::nodes::EeTechTreeOp::ResetEpochRange,
                start as i32,
                end as i32,
            );
        }
        let mut j: i64 = 0;
        while j < super::app_direct::num_pending(pl) {
            let u = direct::pending_unit(pl, j);
            direct::update_tile(u, sf(st).mMap as P);
            if !sf(st).mIsLoadedGame && crate::gamecpp::gameops_direct::un_tile_node(u, &[], &[]) as usize != 0 {
                direct::cu_body(ee_sim::units::cu_world::EE_UNITS_CU_DO_MAKE_AREA_EFFECTS, u);
            }
            rts_add_unit_entry(w, u);
            j += 1;
        }
        if sf(st).mIsLoadedGame {
            rts_release_pending(pl);
        } else {
            h(O::PlAddPendingUnits, pl, &[0, 1]);
        }
        player_body(pl, pb::EE_UNITS_PLAYER_DO_MAP_RESTRICTIONS);
        if sf(st).mIsLoadedGame && (prts(pl).mPlayerID as i64) < map_players(sf(st).mMap as P) {
            super::map::ee_gamecpp_map_sight_pass(sf(st).mMap as *mut c_void, 0, pl as *mut c_void);
        }
        h(O::TechApplySaved, tree, &[]);
        let mut k: i64 = 0;
        while k < crate::tech_tree::objects::class_count() {
            let upgrade = ee_sim::units::player_upgrades::at(pl as u64, k as usize) as P;
            if upgrade == 0 {
                k += 1;
                continue;
            }
            let unit_type = super::app_direct::upgrade_unit_type(upgrade);
            let factor = super::app_direct::variant_factor(unit_type);
            super::app_direct::upgrade_hit_points(upgrade, unit_type, factor, pl);
            k += 1;
        }
        if !media_loaded(w) && i != 0 {
            load_foundations(pl);
        }
        load_unit_media(pl, false);
        i += 1;
    }
    h(O::PlAddPendingUnits, player(w, 0), &[0, 0]);
    if loaded {
        // port (saves from 0.260 on): the computer players' managers are restored once every player is repaired
        // (their tasks name other players' towns, rebuilt by those players' RepairPointers;
        // EEComputerPlayer::RestoreManagers), unless a computer player is replaced on load (the original order then)
        let mut defer = ee_sim::save_versions::EESaveHasTowns(major as u32, minor as u32);
        let mut i: i64 = 0;
        while (i as usize) < super::state::players_len() && defer {
            let cp = pobj(super::state::player(i as usize)).mComputerPlayer.raw();
            defer = cp == 0 || !cpf(cp).mReplaceOnLoad;
            i += 1;
        }
        crate::gamecpp::globals::set!(gDeferComputerPlayerRestore, defer);
        let mut i: i64 = 0;
        while (i as usize) < super::state::players_len() {
            let pl = super::state::player(i as usize);
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_repair_pointers(pl as *mut c_void, major as u32, minor as u32);
            let cp = pobj(pl).mComputerPlayer.raw();
            if cp != 0 && cpf(cp).mReplaceOnLoad {
                ee_gamecpp_world_replace_player(
                    w as *mut c_void,
                    i as u32,
                    major as u32,
                    minor as u32,
                    sf(st).mMap as *mut c_void,
                );
            }
            i += 1;
        }
        crate::gamecpp::globals::set!(gDeferComputerPlayerRestore, false);
        // SAFETY: the C++'s restore of the computer players' deferred managers, on the loading thread
        ee_sim::cp::player_game::ee_cp_pl_restore_deferred(major as u32, minor as u32);
    }
    rts_flush_queued(w);
    if sf(st).mInScenarioEditor == true {
        ee_gamecpp_world_add_computers(w as *mut c_void, st as *mut c_void);
    }
    let mut i: i64 = 0;
    while (i as usize) < super::state::loaded_len() {
        let pl = super::state::loaded(i as usize);
        // SAFETY: a live player
        ee_sim::units::player_kind::ee_units_player_repair_pointers(pl as *mut c_void, major as u32, minor as u32);
        super::player_alloc::delete(super::state::loaded(i as usize));
        i += 1;
    }
}

/// EEWorld::LoadMedia: the shared command confirmation effects and button sounds, once per game.
pub fn ee_gamecpp_world_load_media(w: *mut c_void) {
    let w = w as P;
    if media_loaded(w) {
        return;
    }
    for e in LOAD_EFFECTS {
        h(O::GfxEffectLoad, 0, &[e, 0]);
    }
    for s in BUTTON_SOUNDS {
        h(O::SoundObjectLoad, 0, &[s]);
    }
    wf(w).mMediaLoaded = true;
}

/// EEWorld::UnloadMedia: the per-player foundation media, the shared effects and the button sounds.
pub fn ee_gamecpp_world_unload_media(w: *mut c_void) {
    let w = w as P;
    if media_loaded(w) != true {
        return;
    }
    for i in 1..=16 {
        let pl = player(w, i);
        if pl != 0 {
            unload_foundations(pl);
        }
    }
    for e in UNLOAD_EFFECTS {
        h(O::GfxEffectUnload, 0, &[e]);
    }
    for s in BUTTON_SOUNDS {
        h(O::SoundObjectUnload, 0, &[s]);
    }
    wf(w).mMediaLoaded = false;
}

/// EEWorld::PauseGame (`pause`) and UnpauseGame: a running single-player game on the server; PauseGame answers 2
/// when it is already paused.
pub fn ee_gamecpp_world_pause(pause: bool) -> i32 {
    let running = crate::gamecpp::net::global().is_server()
        && i64::from(crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed)) > 0
        && !super::cheats::multiplayer_session();
    if !running {
        return 0;
    }
    let net = crate::gamecpp::net::global();
    if !pause {
        ee_net::net::ffi_server::ee_net_sv_pause_game(net.server, false);
        h(O::UiPostPauseInformation, 0, &[0]);
        return 0;
    }
    if net.get(ee_net::net::ffi_comms::EeNetCommsField::IsGamePaused) == 0 {
        ee_net::net::ffi_server::ee_net_sv_pause_game(net.server, true);
        h(O::UiPostPauseInformation, 0, &[1]);
        0
    } else {
        2
    }
}

/// EEWorld::ActivateUnit: queued for activation unless NULL, without an id, a path point or already queued.
pub fn ee_gamecpp_world_activate(cx: *mut c_void) {
    let cx = cx as P;
    if cx == 0 || rts(cx).mUnitID as u32 == u32::MAX || ucf(unit_class(cx)).mUnitType == UNIT_TYPE_PATH_POINT {
        return;
    }
    if ee_sim::app::active_ffi::ee_app_active_activate(rts(cx).mUnitID as u32) {
        crate::gamecpp::unit_reference(cx);
    }
}

/// The deactivations queued before the unit had an id (`EEWorld::DeactivateUnit`), each holding a reference, in
/// call order (was EEWorld.cpp's `sUnbornDeactivations`).
static UNBORN: std::sync::Mutex<Vec<P>> = std::sync::Mutex::new(Vec::new());

/// The active lists' reference changes (ee_sim app active.rs), applied to the unit of the id as each is made. A queued
/// entry holds a reference, so a unit it invalidated (out of every list) is still alive and resolved (the original's
/// queues kept pointers); an id with no unit at all is skipped.
fn active_refs(id: u32, delta: i32) {
    let cx = crate::rts::units::ee_rts_unit_resolve_referenced(id) as P;
    if cx == 0 {
        return;
    }
    for _ in 0..delta.max(0) {
        crate::gamecpp::unit_reference(cx);
    }
    for _ in delta.min(0)..0 {
        super::app_direct::unit_dereference(cx);
    }
}

/// The active lists emptied with their references; the waiting deactivations' references go after the queues'.
fn active_clear() {
    ee_sim::app::active::Lists::world().clear(&mut active_refs, &mut || {
        for cx in std::mem::take(&mut *UNBORN.lock().unwrap_or_else(|e| e.into_inner())) {
            super::app_direct::unit_dereference(cx);
        }
    });
}

/// EEWorld::UpdateActiveUnits: the queued unit activations and deactivations applied to the list of units stepped
/// every tick.
pub fn ee_gamecpp_world_update_active() {
    ee_gamecpp_world_queue_born();
    ee_sim::app::active::Lists::world().update(&mut active_refs);
}

/// EEWorld::DeactivateUnit: queued for deactivation unless a path point or already queued; a unit without an id
/// waits by pointer (as the original's queue held it).
pub fn ee_gamecpp_world_deactivate(cx: *mut c_void) {
    let cx = cx as P;
    if ucf(unit_class(cx)).mUnitType == UNIT_TYPE_PATH_POINT {
        return;
    }
    let mut unborn = UNBORN.lock().unwrap_or_else(|e| e.into_inner());
    if unborn.contains(&cx) {
        return;
    }
    if rts(cx).mUnitID as u32 == u32::MAX {
        unborn.push(cx);
        crate::gamecpp::unit_reference(cx);
        return;
    }
    if ee_sim::app::active_ffi::ee_app_active_deactivate(rts(cx).mUnitID as u32) {
        crate::gamecpp::unit_reference(cx);
    }
}

/// EEWorld::QueueBornDeactivations: the waiting deactivations whose units have an id now join the queue; a unit
/// still without one is dropped.
pub fn ee_gamecpp_world_queue_born() {
    let waiting = std::mem::take(&mut *UNBORN.lock().unwrap_or_else(|e| e.into_inner()));
    for cx in waiting {
        if rts(cx).mUnitID as u32 == u32::MAX
            || !ee_sim::app::active_ffi::ee_app_active_deactivate(rts(cx).mUnitID as u32)
        {
            super::app_direct::unit_dereference(cx); // (queued: the reference DeactivateUnit took goes with it)
        }
    }
}

/// EEWorld::RebuildActiveUnits: the active list from the placed units (first parts; units of inactive classes only
/// when dead), the pending queues dropped.
pub fn ee_gamecpp_world_rebuild_active(w: *mut c_void) {
    let _ = w;
    active_clear();
    let mut u = super::app_direct::world_first_unit(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize);
    while u != 0 {
        let cx = complex(u);
        let skip = cx == 0
            || crate::gamecpp::records::cx(cx).mPreviousPart.is_some()
            || rts(cx).mTileX == -10000
            || ucf(unit_class(cx)).mUnitType == UNIT_TYPE_PATH_POINT
            || (ucf(unit_class(u)).mIsInactive && !(uf(cx).mHitPoints <= 0));
        if !skip {
            ee_sim::app::active_ffi::ee_app_active_start(rts(cx).mUnitID as u32);
            crate::gamecpp::unit_reference(cx);
            crate::gamecpp::unit_reference(cx);
        }
        u = tile_next(u);
    }
}

/// EEWorld::Reset: effects and calamities cleared, a fresh calamity helper, every unit removed, the scenario and
/// environment managers dropped.
pub fn ee_gamecpp_world_reset(w: *mut c_void) {
    let w = w as P;
    super::app_direct::clear_effects(wf(w).mEffectManager as P);
    if super::calamity_objects::calamity_manager() != 0 {
        super::calamity_objects::ee_gamecpp_calamity_destroy_all(
            super::calamity_objects::calamity_manager() as *mut c_void
        );
    }
    set_calamity_helper(w, super::persist_parts::new_calamities());
    ee_gamecpp_world_remove_all_units(w as *mut c_void);
    h(O::WDeleteScenario, w, &[]);
    wf(w).mScenarioManager = core::ptr::null_mut();
    h(O::WDeleteEnvironment, w, &[]);
    wf(w).mEnvironmentManager = core::ptr::null_mut();
    rts::reset(w);
}

/// EEWorld::RemoveDisconnectedPlayer: flagged disconnected (unless observing), off its teams, out, its slot freed.
pub fn ee_gamecpp_world_remove_disconnected(w: *mut c_void, id: u32) {
    let w = w as P;
    let pl = player(w, id);
    if !prts(pl).mObserverMode {
        psaved(pl).mDisconnected = true;
    }
    remove_from_teams(w, id);
    ee_gamecpp_world_mark_out(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize as *mut c_void, id);
    prts(pl).mSlot = SLOT_NONE;
}

/// EEWorld::NotifyPlayersLoaded: every player finishes loading its units.
pub fn ee_gamecpp_world_notify_loaded(w: *mut c_void, major: u32, minor: u32) {
    let w = w as P;
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            player_rest(
                player(w, i),
                pr::EE_UNITS_PLAYER_REST_FINISH_UNITS_LOAD,
                0,
                major as i32 as i64,
                minor as i32 as i64,
            );
        }
    }
}

/// EEWorld::ResortUnit: the unit moved to its place in the world's list, sorted by tile x.
pub fn ee_gamecpp_world_resort(u: *mut c_void) {
    let cx = complex(u as P);
    if cx == 0 {
        return;
    }
    let prev = tile_prev(cx);
    let dummy = super::app_direct::dummy_head(prev);
    let mut next = tile_next(cx);
    if dummy != 0 && next == 0 {
        return;
    }
    direct::unlink(cx);
    let mut at;
    if dummy != 0 {
        at = next;
    } else {
        at = prev;
        if next == 0 {
            next = prev;
        }
    }
    let x = rts(cx).mTileX;
    let mut stop: P = 0;
    while next != 0 {
        // one bracket test (the unit's x between at's and next's), then a step back or forward
        if rts(at).mTileX <= x && rts(next).mTileX >= x {
            break;
        }
        if rts(at).mTileX > x {
            next = at;
            at = tile_prev(at);
            stop = super::app_direct::dummy_head(at);
        } else {
            at = next;
            next = tile_next(next);
        }
        if stop != 0 {
            break;
        }
    }
    crate::gamecpp::sim_calls::unit_link(cx, at);
}

/// EEWorld::SetPopulationLimit (`limit`) and SetNumPlayers: the RTSWorld's, then every player's share bonus and
/// civilization population bonus again.
pub fn ee_gamecpp_world_set_count(w: *mut c_void, population: bool, value: u32) {
    let w = w as P;
    if population {
        // RTSWorld::SetPopulationLimit
        wrts(w).mPopulationLimit = value as _;
    } else {
        rts::set_num_players(w, value);
    }
    for i in 1..17 {
        let pl = player(w, i);
        if pl != 0 {
            pfields(pl).mShareBonus = 0;
            crate::civilization::ee_gamecpp_civ_apply_level21(ee_sim::units::player_objects::civilization_of(player(
                w, i,
            )
                as u64) as *mut c_void);
        }
    }
    super::player_hosts::share_bonus(false);
}

/// EEWorld::MarkPlayerOut: observer mode, its game options entry marked out (type 2).
pub fn ee_gamecpp_world_mark_out(w: *mut c_void, id: u32) {
    let w = w as P;
    let entry = hp(O::OptionsPlayerNew, 0, &[]);
    prts(player(w, id)).mObserverMode = true;
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    if id > 0 {
        h(O::WOptionsPlayerGet, world, &[id as i64 - 1, pa(entry)]);
    }
    // SAFETY: the new entry (`EEGameOptionsPlayer`: its record at its address)
    unsafe { (*(entry as *mut crate::app::game_options::EeAppOptionsPlayerFields)).mType = 2 };
    h(O::WOptionsPlayerSet, world, &[(id as i32).wrapping_sub(1) as i64, pa(entry)]);
    h(O::OptionsPlayerDelete, entry, &[]);
}

/// EEWorld::SetTimeOfDay: the time of day, the sun's and moon's light directions.
pub fn ee_gamecpp_world_set_time_of_day(w: *mut c_void, time_of_day: f32) {
    let w = w as P;
    let mut t = GeTransformation::IDENTITY;
    let down = GeVector::new(-1.0, 0.0, 0.0);
    wf(w).mTimeOfDay = time_of_day;
    t.set_orientation(RotationOrder::Ypr, 0.0, 0.0, time_of_day * 6.2831855);
    let sun = t.apply_vector(down);
    let moon = GeVector::new(sun.x * -1.0, sun.y * -1.0, sun.z * -1.0);
    t.set_orientation(RotationOrder::Ypr, 0.0, 0.62831855, 0.0);
    let sun2 = t.apply_vector(sun);
    let moon2 = t.apply_vector(moon);
    t.set_orientation(RotationOrder::Ypr, 0.78539819, 0.0, 0.0);
    wf(w).mSunDirection = t.apply_vector(sun2);
    wf(w).mMoonDirection = t.apply_vector(moon2);
}

/// EEWorld::PlaceQueuedUnits: the queued units on their tiles, the minimap, regions and influence table, linked into
/// the x-sorted list, their contacts found.
pub fn ee_gamecpp_world_place_queued(w: *mut c_void) {
    let w = w as P;
    for (u, at) in crate::rts::world::queued() {
        let (u, mut at) = (u as P, at as P);
        // port: a unit removed between its creation and this placement (Invalidate keeps its node until the node is
        // freed) was linked into the x-sorted list as a dead unit, and the list broke later. It is not placed.
        if !rts(u).mIsValid {
            h(O::LogSkipRemoved, u, &[]);
            continue;
        }
        // likewise the unit to place it after (its creator) may have left the list: search from the head instead
        if at != 0
            && super::app_direct::dummy_head(at) == 0
            && (!rts(at).mIsValid
                || crate::gamecpp::gameops_direct::un_tile_node(at, &[], &[]) as usize == 0
                || tile_prev(at) == 0)
        {
            h(O::LogAfterGone, at, &[]);
            at = 0;
        }
        let x = rts(u).mTileX;
        crate::gamecpp::sim_calls::class_dispatch(
            ee_sim::units::cls_dispatch::EE_UNITS_BODY_ADD_TO_TILE,
            unit_class(u),
            u,
        );
        let (tx, ty) = (rts(u).mTileX, rts(u).mTileY);
        super::minimap::ee_gamecpp_minimap_move_unit(
            super::globals::get!(gMiniMap),
            u as *mut c_void,
            -10000,
            -10000,
            tx as i32,
            ty as i32,
        );
        if crate::gamecpp::gameops_direct::un_tile_node(u, &[], &[]) as usize == 0 {
            continue;
        }
        if hp(O::FxUnitTile, u, &[]) != 0 {
            crate::gamecpp::sim_calls::class_dispatch(
                ee_sim::units::cls_dispatch::EE_UNITS_BODY_ADD_TO_REGION,
                unit_class(u),
                u,
            );
            if ucf(unit_class(u)).mInfluence != 0 {
                let (tx, ty) = (rts(u).mTileX, rts(u).mTileY);
                super::app_direct::influence_add_unit(
                    wf(w).mInfluenceTable as P,
                    u,
                    tx as i64 as i32,
                    ty as i64 as i32,
                );
            }
        }
        if at == 0 {
            let mut head = super::app_direct::world_units_head(w);
            let mut node = super::app_direct::world_first_unit(w);
            while node != 0 && x > rts(node).mTileX {
                head = node;
                node = tile_next(node);
            }
            at = head;
        } else if x != rts(at).mTileX {
            if x < rts(at).mTileX {
                at = tile_prev(at);
                let mut done = false;
                while !done {
                    if super::app_direct::dummy_head(at) == 0 && x < rts(at).mTileX {
                        at = tile_prev(at);
                    } else {
                        done = true;
                    }
                }
            } else {
                while tile_next(at) != 0 && x > rts(tile_next(at)).mTileX {
                    at = tile_next(at);
                }
            }
        }
        crate::gamecpp::sim_calls::unit_link(u, at);
        if uf(u).mHitPoints > 0 && cf(u).mIsCollidable != 0 {
            direct::cu_body(ee_sim::units::cu_world::EE_UNITS_CU_DO_CLEAR_CONTACTS, u);
            direct::cu_body(ee_sim::units::cu_body::EE_UNITS_CU_DO_FIND_CONTACTS, u);
        }
    }
}

/// EEWorld::MovePlayerToSlot: the player to a new lobby slot and name, its old slot and name to the slot's previous
/// holder; the local view switched to it when it takes the local slot.
pub fn ee_gamecpp_world_move_to_slot(slot: u8, new_slot: u8, player_index: u8, name: *mut c_void) {
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    let mut selected: P = 0;
    let old = ee_gamecpp_world_player_by_slot(world as *mut c_void, slot) as P;
    let old_name = hp(O::StrNew, 0, &[]);
    let index = player_index as u32;
    if !(index < num_players(world)) {
        h(O::StrFree, old_name, &[]);
        return;
    }
    let pl = player(world, index);
    let own_slot = prts(pl).mSlot;
    if crate::gamecpp::records::player_is_human(pl) {
        h(O::HumanGetName, pl, &[pa(old_name)]);
    }
    prts(pl).mSlot = new_slot;
    if crate::gamecpp::records::player_is_human(pl) {
        h(O::HumanSetName, pl, &[name as i64]);
    }
    if prts(pl).mSlot == prts(super::records::world_current_player(world)).mSlot {
        let mut u = pobj(player(world, index)).mFirstUnit.raw();
        while u != 0 && ucf(unit_class(u)).mUnitType != UNIT_TYPE_TOWN_CENTER {
            let cx = complex(u);
            if hp(O::FxUnitTile, u, &[]) != 0 || (cx != 0 && crate::gamecpp::records::cx(cx).mContainer.is_some()) {
                selected = u;
            }
            u = next_unit(u);
        }
        let _ = selected;
        wf(world).mCurrentPlayer = index as i32;
        super::minimap::set_viewer(player(world, index));
        super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap));
        super::minimap::ee_gamecpp_minimap_refresh(super::globals::get!(gMiniMap));
        player_body(pl, pb::EE_UNITS_PLAYER_DO_REFRESH_TERRAIN);
        crate::tech_tree::host::ee_gamecpp_tech_update_interface(
            crate::tech_tree::objects::player_tree(pl) as *mut std::ffi::c_void,
            true,
        );
        h(O::UiPostUpdateBackground, 0, &[]);
        crate::gamecpp::globals::set!(gCameraFollowing, false);
    }
    prts(old).mSlot = own_slot;
    let id = prts(pl).mPlayerID as u8 as usize;
    let comms = super::globals::get!(gCommunications) as P;
    if crate::gamecpp::net::global().is_server() {
        super::session_objs::with_server_tail(comms, |t| t.mFastSelectionID = t.mFastSelection[id]);
    } else {
        super::session_objs::with_client_tail(comms, |t| t.mFastSelectionID = t.mFastSelection[id]);
    }
    if crate::gamecpp::records::player_is_human(old) {
        h(O::HumanSetName, old, &[pa(old_name)]);
    }
    h(O::StrFree, old_name, &[]);
}

/// EEWorld::GetPlayerIndex: the player's index in the world, -1 if absent (the last match).
pub fn ee_gamecpp_world_player_index(w: *mut c_void, pl: *mut c_void) -> i32 {
    let w = w as P;
    let mut result: i32 = -1;
    for i in 0..num_players(w) {
        if player(w, i) == pl as P {
            result = i as i32;
        }
    }
    result
}

/// EEWorld::GetPlayerBySlot: the player (Gaia excluded) in a lobby slot, or NULL.
pub fn ee_gamecpp_world_player_by_slot(w: *mut c_void, slot: u8) -> *mut c_void {
    let w = w as P;
    for i in 1..num_players(w) {
        if prts(player(w, i)).mSlot == slot {
            return player(w, i) as *mut c_void;
        }
    }
    std::ptr::null_mut()
}

/// EEWorld::ScreenToWorld: a screen point on the orthographic view plane (y 0) around the viewport's centre.
///
/// # Safety
/// `point` is two floats, `out` three.
pub unsafe fn ee_gamecpp_world_screen_to_world(point: *const [f32; 2], out: *mut [f32; 3]) {
    let scale = 1.0f32 / hd(O::MpViewHalfWidth, 0, &[], &[]);
    // SAFETY: the game's viewport (Rust's storage, for the program's life)
    let ortho = unsafe { (*super::rast::game_viewport()).orthographic_rectangle };
    let size = (ortho.right - ortho.left) * 0.5;
    // SAFETY: the caller's contract
    let (px, py) = unsafe { ((*point)[0], (*point)[1]) };
    let x = (px - hd(O::MpViewXCenter, 0, &[], &[])) * scale;
    let y = (py - hd(O::MpViewYCenter, 0, &[], &[])) * scale;
    // SAFETY: as above
    unsafe { *out = [x * size, 0.0, -(y * size)] };
}

/// EEWorld's resource users (the C++'s `mResourceUsers`, +0x9a4): a resource unit's gatherer count by the unit's
/// handle id. Looked up only, never iterated, never cleared (the world's lifetime: the C++ map was gWorld's member).
static RESOURCE_USERS: std::sync::Mutex<std::collections::BTreeMap<u32, u32>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// EEWorld::ReleaseResourceUser (`delta` -1), AddResourceUser (1), GetResourceUsers (0): a resource unit's gatherer
/// count (an untracked unit starts at 0 when read, 1 when added, and is left alone when released).
pub fn ee_gamecpp_world_resource_users(_w: *mut c_void, u: *mut c_void, delta: i32) -> u32 {
    // EEUnitHandle's key: the RTSUnit's id
    let id = rts(u as P).mUnitID as u32;
    resource_users(&mut RESOURCE_USERS.lock().unwrap_or_else(|e| e.into_inner()), id, delta)
}

fn resource_users(map: &mut std::collections::BTreeMap<u32, u32>, id: u32, delta: i32) -> u32 {
    match delta {
        -1 => {
            if let Some(n) = map.get_mut(&id).filter(|n| **n > 0) {
                *n -= 1;
            }
            0
        }
        1 => {
            let n = map.entry(id).or_insert(0);
            *n = n.wrapping_add(1);
            0
        }
        _ => *map.entry(id).or_insert(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_users_count_as_the_cpp_map_did() {
        let mut m = std::collections::BTreeMap::new();
        assert_eq!(resource_users(&mut m, 7, -1), 0);
        assert!(m.is_empty(), "a release of an untracked unit adds nothing");
        assert_eq!(resource_users(&mut m, 7, 0), 0);
        assert_eq!(m.get(&7), Some(&0), "a read adds the unit at 0");
        resource_users(&mut m, 7, -1);
        assert_eq!(m.get(&7), Some(&0), "not below 0");
        resource_users(&mut m, 7, 1);
        resource_users(&mut m, 7, 1);
        resource_users(&mut m, 8, 1);
        resource_users(&mut m, 7, -1);
        assert_eq!(resource_users(&mut m, 7, 0), 1);
        assert_eq!(resource_users(&mut m, 8, 0), 1);
    }

    #[test]
    fn the_media_lists_hold_the_cpp_constants_in_order() {
        assert_eq!(FOUNDATION_MEDIA, [0x136, 0x132, 0x133, 0x168, 0x2cd, 0x20, 0x1e0]);
        let mut a = LOAD_EFFECTS.to_vec();
        let mut b = UNLOAD_EFFECTS.to_vec();
        a.sort();
        b.sort();
        assert_eq!(a, b, "the same eight effects, in two orders");
        assert_eq!(PROGRESS.len(), 29 - 16 + 1);
        assert_eq!(PROGRESS[0], 0.53333336);
        assert_eq!(PROGRESS[13], 0.96666664);
        assert!(PROGRESS.windows(2).all(|p| p[0] < p[1]));
    }

    #[test]
    fn the_time_of_day_math_matches_the_noon_case() {
        // noon (0.5): the sun's direction before the tilt is the down vector turned half a circle
        let mut t = GeTransformation::IDENTITY;
        t.set_orientation(RotationOrder::Ypr, 0.0, 0.0, 0.5 * 6.2831855);
        let sun = t.apply_vector(GeVector::new(-1.0, 0.0, 0.0));
        assert!((sun.x - 1.0).abs() < 1e-3, "{sun:?}");
    }
}

/// The Rust bodies the world calls directly (were Empire Earth.cpp's one-call cases). The tests run none of them (as
/// the host's cases: a call there is a bug of the test).
/// cbindgen:ignore
pub(crate) mod direct {
    use super::P;
    #[cfg(not(test))]
    use std::ffi::c_void;

    #[cfg(not(test))]
    use ee_sim::units::cu_body::game::ee_units_cu_body;

    /// `player->GetPendingUnit(index)` (an `RTSUnit*`).
    pub fn pending_unit(player: P, index: i64) -> P {
        #[cfg(not(test))]
        return crate::rts::units::ffi::ee_rts_player_pending_unit(player as *mut c_void, index as u32) as P;
        #[cfg(test)]
        panic!("no C++ in the tests (the pending unit {player:#x} {index})")
    }

    /// `unit->RTSUnit::UpdateTile(map)`.
    pub fn update_tile(unit: P, map: P) {
        #[cfg(not(test))]
        crate::rts::units::ffi::ee_rts_unit_update_tile(unit as *mut c_void, map as *mut c_void);
        #[cfg(test)]
        panic!("no C++ in the tests (the tile of {unit:#x} {map:#x})")
    }

    /// `unit->RTSUnit::Unlink()`.
    pub fn unlink(unit: P) {
        #[cfg(not(test))]
        crate::rts::units::ffi::ee_rts_unit_unlink(unit as *mut c_void);
        #[cfg(test)]
        panic!("no C++ in the tests (the unlink of {unit:#x})")
    }

    /// The complex unit's body `what` (ee_sim cu_body: `EE_UNITS_CU_DO_*`) with no arguments.
    pub fn cu_body(what: i32, unit: P) {
        #[cfg(not(test))]
        // SAFETY: a live complex unit, on the simulation thread (the caller's)
        ee_units_cu_body(what, unit as *mut c_void, 0, 0, 0);
        #[cfg(test)]
        panic!("no C++ in the tests (the body {what} of {unit:#x})")
    }

    /// The world's scenario manager's round `op` (ee_sim scenario entry: `EE_SCENARIO_MN_*`).
    pub fn scenario_round(op: u32) {
        #[cfg(not(test))]
        ee_sim::scenario::entry::ee_scenario_en_round(
            crate::gamecpp::records::g_fields().mScenarioManager as *mut c_void,
            op,
            std::ptr::null(),
            0,
            0,
        );
        #[cfg(test)]
        panic!("no C++ in the tests (the scenario round {op})")
    }

    /// `EEUpdateLandContinents()`.
    pub fn update_land_continents() {
        #[cfg(not(test))]
        crate::screens::ui_manager_ffi::ee_screens_update_land_continents();
        #[cfg(test)]
        panic!("no C++ in the tests (the land continents)")
    }
}

/// `EEWorld::SetCalamityHelper` (0x13c1ad): the old chunk deleted unless it is the new one.
fn set_calamity_helper(w: P, helper: P) {
    if helper != wf(w).mCalamityHelper as P {
        super::persist_parts::delete_calamities(wf(w).mCalamityHelper as P);
        wf(w).mCalamityHelper = helper as *mut _;
    }
}
