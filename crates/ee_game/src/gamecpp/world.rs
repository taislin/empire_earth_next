//! The game world's own bodies (was EEWorld.cpp, 0x137ba3..0x13e967): the game's setup from a game state
//! (`StartGame`, `CreatePlayers`, `AddComputerPlayers`), its tear-down (`Clear`, `RemoveAllUnits`, `Reset`), the
//! replacement of a player, the queued placements and the x-sorted unit list (`PlaceQueuedUnits`, `ResortUnit`), the
//! active lists' queues, the diplomacy and slot moves, the shared media, the time of day. Each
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
use ee_sim::app::active::Lists;
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsRtsPlayerFields};

use crate::app::game_options::EeAppOptionsFields;

use ee_sim::units::player_body as pb;
use ee_sim::units::player_lists::{player_op, ListOp, PlayerList};

use super::P;

/// The per-player media the world loads and unloads, in the C++'s order: the foundations 1x1, 2x2, 3x3, 6x6 and
/// the airport's, the citizen and the female citizen.
const FOUNDATION_MEDIA: [i64; 7] = [0x136, 0x132, 0x133, 0x168, 0x2cd, 0x20, 0x1e0];
/// The shared effects LoadMedia loads, in its order (UnloadMedia's order is [`UNLOAD_EFFECTS`]).
const LOAD_EFFECTS: [i64; 8] = [0xb8, 0xb9, 0xba, 0xbc, 0x56, 0x60, 0x62, 0xd2];
const UNLOAD_EFFECTS: [i64; 8] = [0xb8, 0xb9, 0xba, 0xbc, 0x60, 0x62, 0xd2, 0x56];
/// `kSoundButton1`, `kSoundButton2`.
const BUTTON_SOUNDS: [i64; 2] = [0x207, 0x208];
/// `kUnitTypePathPoint`.
/// `kSlotNone`.
const SLOT_NONE: u8 = 0xff;
/// The load progress steps (a unit-local .rdata block of the original).
const PROGRESS: [f32; 14] = [
    0.53333336, 0.56666666, 0.60000002, 0.63333333, 0.66666669, 0.69999999, 0.73333335, 0.76666665, 0.80000001,
    0.83333331, 0.86666667, 0.89999998, 0.93333334, 0.96666664,
];

// ---- the records

fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record
    crate::gamecpp::records::pl_rts_mut(pl)
}

fn pfields<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    // SAFETY: as prts
    crate::gamecpp::records::pl_fields_mut(pl)
}

/// The world's game options (`mGameOptions`), or the lobby's (`gGameOptions`).
fn options<'a>(w: P) -> &'a mut EeAppOptionsFields {
    // SAFETY: the world's member
    crate::gamecpp::records::world_options_mut(w)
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
    crate::gamecpp::records::state_mut(st)
}

fn num_players(w: P) -> u32 {
    wrts(w).mNumPlayers
}

/// One operation on player `pl`'s allies (`mAllies`: ee_sim player_lists.rs).
fn allies(pl: P, op: ListOp) -> u64 {
    player_op(pl as u64, PlayerList::Allies, op)
}

fn player(w: P, i: u32) -> P {
    super::records::world_player(w, i as usize)
}

/// `SetPlayer(index, player)` (RTSWorld's, rts world.rs; its FFI is absent from a test binary).
fn set_player(w: P, index: i32, player: P, binding: pb::TreeBinding) -> P {
    #[cfg(not(test))]
    {
        let tree = crate::rts::world::ffi::set_player_direct(w, index as usize, player, binding);
        ee_sim::tech::tree_objects::tree_raw(tree)
    }
    #[cfg(test)]
    {
        let _ = (w, index);
        match binding {
            pb::TreeBinding::Keep => 0,
            pb::TreeBinding::Bind => {
                ee_sim::tech::tree_objects::tree_raw(pb::game::install_player(None, player as u64, binding))
            }
        }
    }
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
        ui.set_seed(seed as u32);
    }
}

/// A map's `mSize` (`RTSMap`'s record).
fn map_size(m: P) -> i32 {
    // SAFETY: the live map's record
    super::map::rts(m).mSize
}

/// A map's `mU19561C` (the players its visibility words are for).
fn map_players(m: P) -> i64 {
    // SAFETY: as map_size
    super::map::rts(m).mU19561C as i64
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

/// The RTS world's and player's members (rts world.rs, units.rs; the tests run no host).
#[cfg(not(test))]
mod rts {
    use super::P;
    use crate::rts::world::ffi as world;

    /// `RTSWorld::Clear`: the players and the map deleted.
    pub fn clear(owner: &crate::sim_world::WorldCell, w: P) {
        world::clear_direct(owner, w);
    }

    /// `RTSWorld::Reset`.
    pub fn reset(owner: &crate::sim_world::WorldCell, w: P) {
        world::reset_direct(owner, w);
    }

    /// `RTSWorld::SetNumPlayers`.
    pub fn set_num_players(w: P, n: u32) {
        world::set_num_players_direct(w, n);
    }

    /// `RTSPlayer::RemoveKilledUnits`.
    pub fn remove_killed(pl: P) {
        ee_sim::units::player_roster::remove_killed_units(pl as u64);
    }

    /// `EEPlayer::ReleasePendingUnits`.
    pub fn release_pending(pl: P) {
        ee_sim::units::player_units::release_pending_units(pl as u64);
    }
}

#[cfg(test)]
mod rts {
    use super::P;
    pub fn clear(_: &crate::sim_world::WorldCell, _: P) {
        panic!("no host in the tests")
    }
    pub fn reset(_: &crate::sim_world::WorldCell, _: P) {
        panic!("no host in the tests")
    }
    pub fn set_num_players(_: P, _: u32) {
        panic!("no host in the tests")
    }
    pub fn remove_killed(_: P) {
        panic!("no host in the tests")
    }
    pub fn release_pending(_: P) {
        panic!("no host in the tests")
    }
}

use rts::release_pending as rts_release_pending;
pub(crate) use rts::remove_killed as rts_remove_killed;

fn progress(step: usize) {
    crate::screens::ui_objects::ui_set_load_progress(PROGRESS[step - 16]);
}

fn load_foundations(pl: P) {
    for t in FOUNDATION_MEDIA {
        super::pl_upgrade_media(pl, t as usize, true, 0x7f);
    }
}

fn unload_foundations(pl: P) {
    for t in FOUNDATION_MEDIA {
        super::pl_upgrade_media(pl, t as usize, false, 0);
    }
}

/// The queued placements' units dereferenced and the queue emptied.
fn drop_queued(lists: Lists<'_>) {
    for (u, _) in lists.take_placements() {
        super::app_direct::unit_dereference(u as P);
    }
}

/// The player's units' media and, for a built land building, its class's buttons.
fn load_unit_media(owner: &crate::sim_world::WorldCell, pl: P, button_player_of_unit: bool) {
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        ee_sim::units::unit_calls::game::load_media(u as u64, super::is_foundation(u));
        let class = unit_class(u);
        if crate::gamecpp::gameops_direct::uc_is_land_building(class, &[], &[]) != 0 {
            let buttons = super::records::read_unit_in(owner, super::records::UnitKey::Handle(u), |world, unit| {
                if !world.units().get(unit.unit.mComplexUnit?)?.complex.mIsBuilt {
                    return None;
                }
                let owner = if button_player_of_unit {
                    unit.rts.mPlayer.map_or(0, |id| world.player_handle(id) as P)
                } else {
                    pl
                };
                Some((owner, world.class(unit.unit.mUnitClass?)?.fields.mUnitType as i32))
            });
            if let Some((owner, kind)) = buttons {
                super::player_class_media(
                    owner,
                    kind,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                );
            }
        }
        u = next_unit(u);
    }
}

// ---- EEWorld

/// The ctor's members (the world layout registered first; the ghost lock made; the statistics reset).
pub fn ee_gamecpp_world_init(owner: &'static crate::sim_world::WorldCell, w: *mut c_void) {
    let w = w as P;
    #[cfg(not(test))]
    super::unit_objs::world_record_bases_check();
    super::fx_world::register_gfx_layout(owner);
    wf(w).mWindYaw = 0.0;
    wf(w).mEffectManager = core::ptr::null_mut();
    wf(w).mUB80 = 0;
    wf(w).mEnvironmentManager = core::ptr::null_mut();
    wf(w).mCalamityHelper = core::ptr::null_mut();
    ee_gamecpp_world_set_time_of_day(w as *mut std::ffi::c_void, 0.35);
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
    super::stats_history::with(|s| s.reset());
}

/// `gWorld.Clear()` (game core 24: was the hosts' `WorldClear` cases).
pub fn clear_g_world(owner: &crate::sim_world::WorldCell) {
    world_clear(owner, super::global_objects::gWorld.as_mut_ptr() as P);
}

/// EEWorld::Clear: tears down the current game (the end statistics, the media, every unit, ghost, effect, calamity
/// and manager, the minimap and active lists; campaign games back to the campaign screen).
fn world_clear(owner: &crate::sim_world::WorldCell, w: P) {
    wf(w).mClearing = true;
    // ids resolve to the old world's units while it is torn down (a reload has loaded its units already)
    let (session, class_count) =
        owner.update(std::panic::Location::caller(), |world| ee_sim::units::ffi::set_clearing_in(world, true));
    if !ee_base::util::system::ee_util_shutdown_in_progress() && map(w) != 0 {
        super::world_stats::ee_gamecpp_world_record_statistics(w, &session.random);
        super::picker::lock_default(true);
        crate::gamecpp::sim_calls::picker_reset();
        super::picker::lock_default(false);
    }
    if crate::gamecpp::globals::have!(gUIManager) && super::editor_form() != 0 {
        super::ui_editor_clear_selection();
    }
    if super::wstr::len(
        w + core::mem::offset_of!(super::global_objects::WorldM, mGameOptions)
            + super::global_objects::OPT_CAMPAIGN_NAME,
    ) > 0
        && options(w).mCampaignChecksum > 0
        && !wf(w).mLoadingSavedGame
    {
        super::startup::ee_gamecpp_startup_data_paths();
    }
    world_unload_media(w);
    {
        let _guard = session.ghost_units.section.lock();
        clear_ghosts(owner);
    }
    let env = wf(w).mEnvironmentManager as P;
    if env != 0 {
        super::weather::ee_gamecpp_env_set_enabled(env as *mut c_void, false);
        delete_environment(w);
        wf(w).mEnvironmentManager = core::ptr::null_mut();
    }
    super::app_direct::path_manager_call(4);
    let effects = wf(w).mEffectManager as P;
    if effects != 0 {
        super::app_direct::clear_effects(effects);
    }
    world_remove_all_units(w, owner);
    crate::gamecpp::sim_calls::ae_clear(owner, &session.areas, true);
    super::app_direct_ops::w_delete_scenario(w);
    wf(w).mScenarioManager = core::ptr::null_mut();
    owner.update(std::panic::Location::caller(), ee_sim::app::teams_ffi::clear_in);
    if session.environment.calamities.loaded() {
        super::calamity_objects::calamity_destroy_all(owner, &session.environment);
    }
    let n = num_players(w);
    for i in 1..n {
        let pi = player(w, i);
        if pi == 0 || pfields(pi).mHackUnitClass as usize >= class_count {
            continue;
        }
        for j in 1..n {
            let pj = player(w, j);
            if pj != 0 {
                let hack = pfields(player(w, i)).mHackUnitClass as i64;
                super::player_class_media(pj, hack as i32, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD);
                let hack = pfields(player(w, i)).mHackUnitClass as i64;
                super::player_class_media(
                    pj,
                    hack as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS,
                );
            }
        }
        pfields(player(w, i)).mHackUnitClass = 0xffff_ffff; // kNoUnitClass
    }
    rts::clear(owner, w);
    if crate::gamecpp::globals::have!(gUserInterface) {
        ui_post_update_background();
    }
    super::startup::ee_gamecpp_startup_stop_sounds();
    crate::rts::minimap::remove(&session.minimap);
    super::app_direct::path_manager_call(2);
    crate::gamecpp::globals::set!(gLocalPlayerOut, false);
    active_clear(owner);
    super::globals::set!(gCollisionDetectionUnit, 2000);
    super::persist_parts::delete_calamities(wf(w).mCalamityHelper as P);
    wf(w).mCalamityHelper = core::ptr::null_mut();
    super::app_direct_ops::w_delete_influence(w);
    wf(w).mInfluenceTable = core::ptr::null_mut();
    wf(w).mLagStatus = 0;
    if crate::gamecpp::globals::have!(gSoundManager) {
        ee_audio::sound::managerobj::ee_sound_manager_set_muted(super::globals::get!(gSoundManager) as usize, false);
    }
    crate::screens::civ_whole::free_editable();
    owner.update(std::panic::Location::caller(), |world| ee_sim::units::ffi::set_clearing_in(world, false));
    wf(w).mClearing = false;
}

/// EEWorld::RestartUnits (`on`) and RefreshUnits: every unit's sight on (off), the local player's terrain refreshed.
pub fn ee_gamecpp_world_sight_all(owner: &crate::sim_world::WorldCell, w: *mut c_void, on: bool) {
    let w = w as P;
    let mut u =
        super::records::read_unit_in(
            owner,
            super::records::UnitKey::FirstPlaced,
            |_, unit| Some(unit.as_handle() as P),
        )
        .unwrap_or_default();
    while u != 0 {
        ee_sim::units::unit_calls::game::sight_here(u as u64, on);
        u = tile_next(u);
    }
    ee_sim::units::player_body::refresh_terrain_visibility(
        &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
        super::records::world_current_player(w) as u64,
    );
}

/// The civilization's effects (including game-owned media) must run before
/// any player repairs. Failed upgrades do not abort pointer repair.
fn repair_loaded_player(
    owner: &crate::sim_world::WorldCell,
    player: u64,
    version: (u32, u32),
    pending: Option<&mut ee_sim::cp::player_game::DeferredManagers>,
) {
    crate::civilization::reapply_purchased(player);
    let computer = ee_sim::units::player_kind::is_computer(player).then(|| ee_sim::cp::player_game::ctx_of(player));
    let mut groups = ee_sim::units::group_host::GameGroups::for_owner(owner);
    let repair = ee_sim::units::player_body::begin_repair(&mut groups, player, version);
    #[cfg(not(test))]
    let blink = repair.needs_blink().then(|| crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(true));
    #[cfg(test)]
    let blink = repair.needs_blink().then_some(0);
    let result = repair.finish(&mut groups, blink);
    if let Some(ctx) = computer {
        ee_sim::cp::player_game::repair_managers(ctx, version, result, pending);
    }
}

/// EEWorld::ReplacePlayer: a human player copied from the player by a save and load replaces it; the old player's
/// units killed, its alliances, pending units and media moved to the copy.
fn world_replace_player(owner: &crate::sim_world::WorldCell, w: P, index: u32, major: u32, minor: u32, m: *mut c_void) {
    let memory = super::persistent::MemFile::new(1000, 1);
    let file = memory.0;
    let old = player(w, index);
    ee_sim::units::placement::flush_in(owner);
    let new = super::player_alloc::new(super::player_alloc::NewKind::Human, 0, 0);
    ee_sim::units::player_save::player_save(
        owner,
        old as u64,
        ee_sim::units::player_save::SaveFile { file, major, minor },
    );
    super::mem_file_rewind(file);
    ee_sim::units::player_save::player_load(
        owner,
        new as u64,
        ee_sim::units::player_save::SaveFile { file, major, minor },
        crate::tech_tree::host::Game,
    );
    ee_sim::units::player_roster::kill_all(old as u64);
    drop_queued(Lists::Session(owner));
    for i in 0..num_players(w) {
        if old != player(w, i) {
            let mut j = 0;
            while j < allies(player(w, i), ListOp::Len) {
                if allies(player(w, i), ListOp::At(j as usize)) as P != old {
                    j += 1;
                    continue;
                }
                ee_sim::units::player_rest::remove_ally(
                    &mut ee_sim::units::player_rest::game::Game,
                    player(w, i) as u64,
                    old as u64,
                );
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
    let tech = set_player(w, index as i32, new, pb::TreeBinding::Bind);
    let mut pending = ee_sim::units::player_units::PendingPlacements::new(new as u64);
    owner.update(std::panic::Location::caller(), |world| pending.queue_in(world, m as u64, false));
    rts_release_pending(new);
    super::app_direct_ops::tech_apply_saved(tech);
    if !media_loaded(w) && prts(new).mPlayerID > 0 {
        load_foundations(new);
    }
    load_unit_media(owner, new, true);
    repair_loaded_player(owner, new as u64, (major, minor), None);
}

/// EEWorld::RemoveAllUnits: every player's units (pending ones included) killed and removed, the queued placements
/// dropped, the unit list emptied.
fn world_remove_all_units(w: P, owner: &crate::sim_world::WorldCell) {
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
        super::app_direct_ops::pl_add_pending_units(pl, false, true);
        ee_sim::units::player_roster::kill_all(pl as u64);
    }
    drop_queued(Lists::Session(owner));
    owner.update(std::panic::Location::caller(), ee_sim::units::placement::reset_in);
    if was_clear {
        wf(w).mClearing = false;
    }
}

/// EEWorld::ClearGhostUnits: every ghost unit deleted, under the ghost lock.
pub fn clear_ghosts(owner: &crate::sim_world::WorldCell) {
    let _world = super::WorldReadGuard::acquire();
    ee_sim::app::ghosts::clear(owner);
}

/// EEWorld::SetDiplomaticStance: the stance; the teams joined when the alliance becomes mutual, split when a mutual
/// alliance ends.
pub fn ee_gamecpp_world_set_stance(w: *mut c_void, id: u32, other: i32, stance: i32) {
    let w = w as P;
    let pl = player(w, id);
    let ot = player(w, other as u32);
    ee_sim::units::player_diplomacy::WorldStance {
        ids: [id, other as u32],
        players: [pl as u64, ot as u64],
        stance: stance as u32,
        map: map(w) != 0,
    }
    .apply(super::minimap::redraw_if_installed);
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
    let players: Vec<_> = (0..num_players(w)).map(|i| player(w, i) as u64).collect();
    let report = ee_sim::units::player_rest::MediaReport::capture(&players, leaks);
    for player in report.players {
        if let Some(row) = player {
            row.write(|bytes| crate::preload_media::print(file, bytes));
        }
        dump_file_bytes(file, b"\n\n");
    }
    crate::preload_media::dump_effect_ids(file);
    crate::preload_media::dump_graphic_objects(file);
    crate::preload_media::dump_sounds(file);
    super::db_media::ee_gamecpp_db_button_dump(file as *mut c_void);
    super::db_media::ee_gamecpp_db_terrain_dump(file as *mut c_void);
    super::app_direct::dump_textures_and_models(file);
    if leaks {
        super::unit_complex_host::dump_unit_leaks(file as *mut _, report.leaks);
        dump_file_bytes(file, b"REFERENCE COUNTED MEMORY LEAKS\n\n");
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
    world_mark_out(w, id);
    let reveal = !options(w).mIsScenarioGame || won;
    let now =
        if super::globals::get!(gPhysics).is_null() { 0 } else { super::records::g_physics_saved().mGameTime as u32 };
    ee_sim::units::player_diplomacy::Departure::Finished { reveal, time: now }.record(pl as u64, id);
    direct::end_cinematic();
    if pl == player(w, current(w) as u32) {
        super::minimap::ee_gamecpp_minimap_redraw();
        crate::gamecpp::globals::set!(gLocalPlayerOut, true);
    }
}

/// EEWorld::AddComputerPlayers: the empty slots after the state's players filled with computer players in unused
/// colours and 999,999 of each resource (the scenario editor), their foundation media loaded.
fn world_add_computers(w: P, _st: P) {
    let name = super::str_new();
    let mut used = [false; 17];
    let mut i: u32 = 0;
    while (i as usize) < super::state::players_len() {
        for c in 0..=16usize {
            let mut col = [0.0f32; 3];
            ee_data::tables::ee_data_player_color(c as usize, 0, &mut col);
            let pl_c = super::pobj(player(w, i)).mColor;
            if col[0] == pl_c.red && col[1] == pl_c.green && col[2] == pl_c.blue {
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
        super::wstr::resource(name, ee_base::string_ids::IDS_COMPUTER as i64);
        let pl = super::player_alloc::new(super::player_alloc::NewKind::Computer, name, i as u32);
        for c in 0..=16usize {
            if used[c] {
                continue;
            }
            super::set_player_color(pl, c as usize);
            used[c] = true;
            break;
        }
        ee_sim::units::player_rest::set_all_resources(&mut ee_sim::units::player_rest::game::Game, pl as u64, 999999);
        set_player(w, i as i32, pl, pb::TreeBinding::Keep);
        if media_loaded(w) || i == 0 {
            i += 1;
            continue;
        }
        load_foundations(pl);
        i += 1;
    }
    super::str_free(name);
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
    let seed = super::records::user_interface().seed() as u64;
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
        let slot = super::global_objects::opt_slot(opt, (id - 1) as u32);
        // SAFETY: a live game options slot
        let choice = super::records::opt_player_mut(slot).mEngine;
        let picked = crate::cp_engine::ee_cp_engine_resolve(choice as u64, seed, id - 1, id);
        crate::ai_host::engine_set_fresh(cp as *mut c_void, picked);
    }
}

/// The teams of the state (StartGame's), or the teams rebuilt.
fn start_teams(owner: &crate::sim_world::WorldCell, w: P) {
    if super::teams::state_to_world(owner) > 0 {
        let mut i = num_players(w);
        while i <= 16 {
            if player(w, i) == 0 {
                owner
                    .update(std::panic::Location::caller(), |world| ee_sim::app::teams_ffi::remove_player_in(world, i));
            }
            i += 1;
        }
    } else {
        let players = num_players(w);
        owner.update(std::panic::Location::caller(), |world| ee_sim::app::teams_ffi::rebuild_in(world, players));
        ee_gamecpp_world_gaia_stances(w as *mut c_void);
    }
}

/// EEWorld::StartGame: the world set up from a game state (map, players, teams, local player, camera, sight,
/// minimap, calamities, music, media), the load progress reported; in multiplayer the local player found by name.
pub fn ee_gamecpp_world_start_game(owner: &crate::sim_world::WorldCell, w: *mut c_void, st: *mut c_void, locked: bool) {
    let (w, st) = (w as P, st as P);
    // a new game: the scenario's military targets of the last one are gone (the triggers set this game's)
    ee_sim::scenario::effect_ai::clear_targets();
    let mut local: u32 = 0;
    let loaded = sf(st).mIsLoadedGame;
    let mut moved = false;
    if !locked {
        crate::gamecpp::app_direct::world_write_lock(w, true);
    }
    super::stats_history::with(|s| s.reset());
    // SAFETY: the state's lock, made by its constructor
    super::ts_lock(sf(st).mLock as P).read_lock(&ee_base::ts::PlatHost);
    crate::screens::ui_objects::ui_set_load_progress(0.5);
    super::options::ee_gamecpp_options_assign(
        super::records::world_options_ptr(w) as *mut c_void,
        super::records::state_options_ptr(core::ptr::addr_of!(super::global_objects::gGameState) as P) as *const c_void,
    );
    ee_sim::units::uu_cases::set_sight_updates(false);
    set_ui_seed(sf(st).mRandomSeed);
    super::world_set_map(owner, w, sf(st).mMap as P);
    super::graphics_release_scene();
    super::app_direct_ops::w_set_effect_manager(w, sf(st).mEffectManager as P);
    if sf(st).mInScenarioEditor == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, 17);
    } else {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, super::state::players_len() as u32);
    }
    progress(16);
    wf(w).mInCinematic = false;
    wf(w).mSavedGameSpeed = 0.0;
    wf(w).mMaxPlayers = sf(st).mNumPlayersMade;
    // New games stage zeros. A loaded state must not overwrite the running
    // game's counters until this point, after the old world has been cleared.
    let ids = ee_sim::units::player_areas::AreaIds { town: sf(st).mTownIDCounter, herd: sf(st).mHerdIDCounter as u16 };
    // Keep the pending continent block and its AI session through map
    // initialization. The trace reset must still precede player creation.
    let (saved_regions, ai_session, session) = owner.update(std::panic::Location::caller(), |world| {
        world.area_ids = ids;
        let regions = if loaded { ee_sim::astar::cm_file::take_regions(world) } else { None };
        (regions, world.ai_session().clone(), world.shared.clone())
    });
    let environment = &session.environment;
    crate::gamecpp::globals::set!(gHerdUnreadValue, 0);
    super::app_direct_ops::w_create_influence_table(w, map(w));
    progress(17);
    if crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::NumHumanPlayers) > 1 {
        let mut i: u32 = 0;
        while (i as usize) < super::state::players_len() {
            if !super::app_direct_ops::st_player_is_local_name(super::state::player(i as usize)) {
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
    super::app_direct::continents_clear(owner, map(w));
    progress(19);
    super::app_direct_ops::w_create_minimap(&owner.shared().minimap, w);
    progress(20);
    wf(w).mUsingCarbon = sf(st).mUsingCarbon;
    ee_sim::ai::next_game::trace::ee_ai_new_game(&ai_session);
    drop(ai_session);
    world_create_players(owner, w, st);
    progress(21);
    if sf(st).mInScenarioEditor == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, 17);
    } else {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, super::state::players_len() as u32);
    }
    for i in 0..num_players(w) {
        crate::civilization::ee_gamecpp_civ_apply_deferred(player(w, i) as u64);
    }
    // a scenario's, a campaign's or the scenario editor's seats play the AI the game options name
    apply_engines(w);
    owner.update(std::panic::Location::caller(), ee_sim::ai::next_game::schedule::collect_computer_players);
    progress(22);
    start_teams(owner, w);
    wf(w).mNumberOfWondersToWin = state_options(st).mWondersForVictory;
    wf(w).mVictoryEnabled = state_options(st).mVictory;
    ee_gamecpp_world_set_time_of_day(w as *mut std::ffi::c_void, sf(st).mTimeOfDay);
    super::app_direct::set_game_speed(w, sf(st).mGameSpeed);
    let observer = prts(super::records::world_current_player(w)).mObserverMode;
    crate::gamecpp::globals::set!(gLocalPlayerOut, observer);
    // the owning setters (SetScenarioManager 0x13a237, SetEnvironmentManager 0x13c1e3): the old one deleted
    super::app_direct_ops::w_delete_scenario(w);
    wf(w).mScenarioManager = sf(st).mScenarioManager as *mut _;
    delete_environment(w);
    wf(w).mEnvironmentManager = sf(st).mEnvironmentManager as *mut _;
    super::weather::install_manager(wf(w).mEnvironmentManager as P);
    wf(w).mTeamsLocked = state_options(st).mLockTeams;
    wf(w).mUnitImprovementsAllowed = sf(st).mUnitImprovementsAllowed;
    wf(w).mCheatsEnabled = state_options(st).mCheatCodes;
    let mut camera = super::camera_io::CameraIoHost::new(owner, &session.camera);
    camera.reset_for_start();
    if moved == true {
        let width = map_size(map(w));
        let height = map_size(map(w));
        let center = Ge3DPoint::new(width as f32 * 0.5, height as f32 * 0.5, 0.0);
        camera.set_location(center, true, true);
    } else {
        // SAFETY: the state's record
        let center = super::records::state_mut(st).mMapCenter;
        camera.set_location(center, false, true);
    }
    camera.set_changed();
    super::state::ee_gamecpp_state_repair_restorables(&session);
    progress(23);
    ee_sim::units::uu_cases::set_sight_updates(true);
    if loaded {
        let checksum = st + super::global_objects::STATE_CHECKSUM;
        super::utilities::ee_gamecpp_report_load_failure(c"Game loaded.", false, checksum as *mut c_void);
    } else {
        super::utilities::ee_gamecpp_report_load_failure(c"Game initialized.", false, std::ptr::null_mut());
    }
    if num_players(w) as i64 != map_players(map(w)) {
        super::map::map_set_player_count(map(w), num_players(w) as u32);
    }
    if sf(st).mRevealMap == true {
        crate::sim_world::WorldScope::with_current(|scope| {
            ee_sim::app::sight_capture::whole(
                scope.token(),
                Some(&session.recording),
                ee_sim::app::sight_capture::Sight::Reveal,
                0,
                || {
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
                                ts::player_sight(pl, tile as u64, [x, y], false, true);
                                ts::player_sight(pl, tile as u64, [x, y], false, false);
                            }
                            x += 1;
                        }
                        y += 1;
                    }
                },
            )
        });
    }
    super::minimap::ee_gamecpp_minimap_redraw_all();
    super::minimap::ee_gamecpp_minimap_redraw();
    super::minimap::ee_gamecpp_minimap_refresh();
    ee_gamecpp_world_sight_all(owner, w as *mut c_void, true);
    super::minimap::ee_gamecpp_minimap_redraw_all();
    super::minimap::ee_gamecpp_minimap_redraw();
    super::minimap::ee_gamecpp_minimap_refresh();
    progress(24);
    if let Some(block) = saved_regions {
        super::app_direct::continents_restore(owner, &block); // port (0.263): the saved regions (it builds them itself if it cannot read them)
    } else {
        super::app_direct::continents_build_regions(owner, map(w));
    }
    super::app_direct::path_manager_call(2);
    progress(25);
    if (wf(w).mEnvironmentManager as P) != 0 {
        let enabled = super::records::settings().mDisplayWeatherEffects && !super::cheats::multiplayer_session();
        super::weather::ee_gamecpp_env_set_enabled(wf(w).mEnvironmentManager as *mut c_void, enabled);
    }
    set_calamity_helper(w, sf(st).mCalamityHelper as P);
    let helper = super::persist_parts::pch(wf(w).mCalamityHelper as P);
    helper.owner = Some(environment.clone());
    if let Some(list) = helper.calamities() {
        let v = super::records::state_mut(st);
        let (major, minor) = (v.mMajorVersion as u32, v.mMinorVersion as u32);
        super::calamity_objects::calamity_restore(owner, environment, major, minor, list);
    }
    progress(26);
    super::ts_lock(sf(st).mLock as P).read_unlock(&ee_base::ts::PlatHost);
    super::music_io::request_intensity(1);
    #[cfg(not(test))]
    super::music_io::request_start();
    super::ambient_io::game_set_enabled_by_preference();
    super::ambient_io::game_restart();
    super::graphics_release_scene();
    #[cfg(not(test))]
    super::scenario_host::graphics_post(0x503, 0);
    super::picker::lock_default(true);
    crate::gamecpp::sim_calls::picker_reset();
    super::picker::lock_default(false);
    super::minimap::ee_gamecpp_minimap_refresh();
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
    session.clock.update(|physics| {
        physics.mGameStarted = true;
        physics.mAutoSaveClock = 0;
    });
    if sf(st).mMajorVersion == 0 && sf(st).mMinorVersion <= 0x98 {
        for i in 1..num_players(w) {
            let pl = super::records::g_player(i as usize);
            let color = super::pobj(pl).mColor;
            let idx = ee_data::tables::ee_data_player_color_find(color.red, color.green, color.blue) as u32;
            let slot = super::global_objects::opt_slot(super::records::world_options_ptr(w), (i - 1) as u32);
            super::records::at_head_mut::<crate::app::game_options::EeAppOptionsPlayerFields>(slot, 0).mColor = idx;
        }
    }
    if super::wstr::len(
        super::records::g_world()
            + core::mem::offset_of!(super::global_objects::WorldM, mLobbyOptions)
            + super::global_objects::OPT_CAMPAIGN_NAME,
    ) > 0
        && lobby_options().mCampaignChecksum > 0
    {
        // Snapshot the state's names before restoration can reenter the world.
        #[cfg(not(test))]
        {
            let opts = super::records::state_options_ptr(st);
            let campaign = super::wstr::bytes(opts + super::global_objects::OPT_CAMPAIGN_NAME);
            let scenario = super::wstr::bytes(opts + super::global_objects::OPT_SCENARIO_NAME);
            let checksum = state_options(st).mCampaignChecksum;
            crate::campaign::EeCampaignProgress::default()
                .restore_civilization(b"default", &campaign, &scenario, checksum);
        }
    }
    let civ_name = super::str_new();
    let lobby = super::records::lobby_options_ptr() as *mut std::ffi::c_void;
    if super::options::ee_gamecpp_options_campaign_map_name(lobby, civ_name as *mut std::ffi::c_void) {
        super::pl_civ_set_name(super::records::world_current_player(w), civ_name);
    }
    let load_type = state_options(st).mLoadType;
    if load_type == 0 || load_type == 3 {
        #[cfg(not(test))]
        crate::screens::chat_log_ffi::ee_screens_chat_log_clear();
    }
    world_load_media(w);
    progress(28);
    direct::prepare_and_apply_pending(&session);
    progress(29);
    rebuild_active(owner);
    if crate::screens::ui_objects::in_scenario_editor() && wf(w).mGameScreenActive == true {
        ee_gamecpp_world_set_count(w as *mut std::ffi::c_void, false, sf(st).mNumPlayersMade as u32);
    }
    if sf(st).mIsLoadedGame == true {
        world_notify_loaded(w, sf(st).mMajorVersion as u32, sf(st).mMinorVersion);
    }
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            ee_sim::units::player_native::restart_towns_in(owner, player(w, i) as u64);
            ee_sim::units::player_body::restore_patrols(
                &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
                player(w, i) as u64,
            );
        }
    }
    wf(w).mLoadingPlayerMedia = true;
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            ee_sim::units::player_body::kill_stranded_units(
                &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
                player(w, i) as u64,
            );
        }
    }
    wf(w).mLoadingPlayerMedia = false;
    update_land_continents(owner);
    wf(w).mUserPaused = false;
    wf(w).mLagStatus = 0;
    if !locked {
        crate::gamecpp::app_direct::world_write_lock(w, false);
    }
    super::str_free(civ_name);
}

/// `EEUpdateLandContinents()`.
pub(crate) fn update_land_continents(owner: &crate::sim_world::WorldCell) {
    let mut sweep = ee_sim::units::uu_cloak::LandSweep::default();
    while let Some(query) = owner.update(std::panic::Location::caller(), |world| sweep.next_in(world)) {
        sweep = query.resolve();
    }
}

/// EEWorld::CreatePlayers: the game state's players installed (their pending units placed, tech trees, map
/// restrictions and variant hit points applied, media loaded); a loaded game's pointers repaired and flagged computer
/// players replaced.
fn world_create_players(owner: &crate::sim_world::WorldCell, w: P, st: P) {
    let loaded = sf(st).mIsLoadedGame;
    let major = sf(st).mMajorVersion as i64;
    let minor = sf(st).mMinorVersion as i64;
    let mut i: i64 = 0;
    while (i as usize) < super::state::players_len() {
        let pl = super::state::player(i as usize);
        let tree = set_player(w, i as i32, pl, pb::TreeBinding::Bind);
        if !crate::tech_tree::objects::is_loaded(tree) {
            let o = state_options(st);
            let (start, end) = (o.mEpochStart as i64, o.mEpochEnd as i64);
            crate::tech_tree::host::Game.tree(tree).reset_epoch_range(start as i32, end as i32);
        }
        let mut placements = ee_sim::units::player_units::PendingPlacements::new(pl as u64);
        loop {
            let (map, effects) = (sf(st).mMap as u64, !sf(st).mIsLoadedGame);
            let Some(unit) =
                owner.update(std::panic::Location::caller(), |world| placements.queue_in(world, map, effects))
            else {
                break;
            };
            ee_sim::units::cu_world::make_area_effects(&mut ee_sim::units::cu_body::game::Game::default(), unit);
            owner.update(std::panic::Location::caller(), |world| ee_sim::units::placement::queue_in(world, unit, 0));
        }
        if sf(st).mIsLoadedGame {
            rts_release_pending(pl);
        } else {
            super::app_direct_ops::pl_add_pending_units(pl, false, true);
        }
        let mut groups = ee_sim::units::group_host::GameGroups::for_owner(owner);
        for dock in pb::apply_map_restrictions(&mut groups, pl as u64) {
            #[cfg(not(test))]
            crate::screens::hud_shortcuts::live::dock(dock);
            #[cfg(test)]
            let _ = dock;
        }
        if sf(st).mIsLoadedGame && (prts(pl).mPlayerID as i64) < map_players(sf(st).mMap as P) {
            ee_sim::units::tile_sight_host::fog_seen(pl as u64);
        }
        super::app_direct_ops::tech_apply_saved(tree);
        let mut start = 0;
        while let Some(next) = ee_sim::units::player_upgrades::next_upgrade(pl as u64, start) {
            super::app_direct::upgrade_hit_points(next.upgrade as P, i64::from(next.unit_type), next.factor, pl);
            start = next.index + 1;
        }
        if !media_loaded(w) && i != 0 {
            load_foundations(pl);
        }
        load_unit_media(owner, pl, false);
        i += 1;
    }
    super::app_direct_ops::pl_add_pending_units(player(w, 0), false, false);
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
        let mut pending = defer.then(ee_sim::cp::player_game::DeferredManagers::default);
        let mut i: i64 = 0;
        while (i as usize) < super::state::players_len() {
            let pl = super::state::player(i as usize);
            repair_loaded_player(owner, pl as u64, (major as u32, minor as u32), pending.as_mut());
            let cp = pobj(pl).mComputerPlayer.raw();
            if cp != 0 && cpf(cp).mReplaceOnLoad {
                world_replace_player(owner, w, i as u32, major as u32, minor as u32, sf(st).mMap as *mut c_void);
            }
            i += 1;
        }
        if let Some(managers) = pending {
            managers.restore((major as u32, minor as u32));
        }
    }
    ee_sim::units::placement::flush_in(owner);
    if sf(st).mInScenarioEditor == true {
        world_add_computers(w, st);
    }
    let mut i: i64 = 0;
    while (i as usize) < super::state::loaded_len() {
        let pl = super::state::loaded(i as usize);
        repair_loaded_player(owner, pl as u64, (major as u32, minor as u32), None);
        super::player_alloc::delete(super::state::loaded(i as usize));
        i += 1;
    }
}

/// EEWorld::LoadMedia: the shared command confirmation effects and button sounds, once per game.
fn world_load_media(w: P) {
    if media_loaded(w) {
        return;
    }
    crate::preload_media::effect_batch(LOAD_EFFECTS, true);
    for s in BUTTON_SOUNDS {
        super::sound_object_load(s as i32, true);
    }
    wf(w).mMediaLoaded = true;
}

/// EEWorld::UnloadMedia: the per-player foundation media, the shared effects and the button sounds.
fn world_unload_media(w: P) {
    if media_loaded(w) != true {
        return;
    }
    for i in 1..=16 {
        let pl = player(w, i);
        if pl != 0 {
            unload_foundations(pl);
        }
    }
    crate::preload_media::effect_batch(UNLOAD_EFFECTS, false);
    for s in BUTTON_SOUNDS {
        super::sound_object_load(s as i32, false);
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
        ui_post_pause_information(false);
        return 0;
    }
    if net.get(ee_net::net::ffi_comms::EeNetCommsField::IsGamePaused) == 0 {
        ee_net::net::ffi_server::ee_net_sv_pause_game(net.server, true);
        ui_post_pause_information(true);
        0
    } else {
        2
    }
}

/// Pending queues, waiting deactivations, and stepped references drain in that order.
fn active_clear(owner: &crate::sim_world::WorldCell) {
    let lists = Lists::Session(owner);
    lists.clear(&mut |id, delta| lists.adjust_holders(id, delta, super::unit_dereference), &mut || {
        for cx in lists.take_unborn() {
            super::unit_dereference(cx as P);
        }
    });
}

/// EEWorld::RebuildActiveUnits: the active list from the placed units (first parts; units of inactive classes only
/// when dead), the pending queues dropped.
pub(crate) fn rebuild_active(owner: &crate::sim_world::WorldCell) {
    // Releasing the old references can destroy units and reenter the world.
    active_clear(owner);
    owner.update(std::panic::Location::caller(), ee_sim::app::active::start_placed);
}

/// EEWorld::Reset: effects and calamities cleared, a fresh calamity helper, every unit removed, the scenario and
/// environment managers dropped.
pub fn ee_gamecpp_world_reset(world: &crate::sim_world::WorldCell, w: *mut c_void) {
    let w = w as P;
    super::app_direct::clear_effects(wf(w).mEffectManager as P);
    let owner = super::persist_parts::calamity_owner(wf(w).mCalamityHelper as P);
    if let Some(env) = &owner {
        if env.calamities.loaded() {
            super::calamity_objects::calamity_destroy_all(world, env);
        }
    }
    let helper = super::persist_parts::new_calamities();
    super::persist_parts::pch(helper).owner = owner;
    set_calamity_helper(w, helper);
    world_remove_all_units(w, world);
    super::app_direct_ops::w_delete_scenario(w);
    wf(w).mScenarioManager = core::ptr::null_mut();
    delete_environment(w);
    wf(w).mEnvironmentManager = core::ptr::null_mut();
    rts::reset(world, w);
}

/// EEWorld::RemoveDisconnectedPlayer: flagged disconnected (unless observing), off its teams, out, its slot freed.
pub fn ee_gamecpp_world_remove_disconnected(w: *mut c_void, id: u32) {
    let w = w as P;
    let pl = player(w, id);
    ee_sim::units::player_diplomacy::Departure::Disconnected.record(pl as u64, id);
    world_mark_out(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize, id);
    prts(pl).mSlot = SLOT_NONE;
}

/// EEWorld::NotifyPlayersLoaded: every player finishes loading its units.
fn world_notify_loaded(w: P, major: u32, minor: u32) {
    for i in 0..num_players(w) {
        if player(w, i) != 0 {
            ee_sim::units::player_rest::finish_units_load(
                &mut ee_sim::units::player_rest::game::Game,
                player(w, i) as u64,
                major as i32,
                minor as i32,
            );
        }
    }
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
            crate::civilization::ee_gamecpp_civ_apply_level21(pl as u64);
        }
    }
    super::player_hosts::share_bonus(false);
}

/// EEWorld::MarkPlayerOut: observer mode, its game options entry marked out (type 2).
fn world_mark_out(w: P, id: u32) {
    let entry = super::options_player_new();
    prts(player(w, id)).mObserverMode = true;
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    if id > 0 {
        let src = super::global_objects::opt_slot(super::records::world_options_ptr(world), id - 1);
        super::opt_player_assign(entry, src);
    }
    super::records::opt_player_mut(entry).mType = 2;
    let dst = super::global_objects::opt_slot(super::records::world_options_ptr(world), id.wrapping_sub(1));
    super::opt_player_assign(dst, entry);
    super::options_player_delete(entry);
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

/// EEWorld::MovePlayerToSlot: the player to a new lobby slot and name, its old slot and name to the slot's previous
/// holder; the local view switched to it when it takes the local slot.
pub fn ee_gamecpp_world_move_to_slot(
    owner: &crate::sim_world::WorldCell,
    slot: u8,
    new_slot: u8,
    player_index: u8,
    name: *mut c_void,
) {
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    let old = ee_gamecpp_world_player_by_slot(world as *mut c_void, slot) as P;
    let old_name = super::str_new();
    let index = player_index as u32;
    if !(index < num_players(world)) {
        super::str_free(old_name);
        return;
    }
    let pl = player(world, index);
    let own_slot = prts(pl).mSlot;
    if crate::gamecpp::records::player_is_human(pl) {
        super::human_get_name(pl, old_name);
    }
    prts(pl).mSlot = new_slot;
    if crate::gamecpp::records::player_is_human(pl) {
        super::human_set_name(pl, name as P);
    }
    if prts(pl).mSlot == prts(super::records::world_current_player(world)).mSlot {
        // The old scan only assigned an unused local. No unit is selected
        // on a slot transfer; refresh the local player's UI directly.
        wf(world).mCurrentPlayer = index as i32;
        super::minimap::ee_gamecpp_minimap_redraw();
        super::minimap::ee_gamecpp_minimap_refresh();
        ee_sim::units::player_body::refresh_terrain_visibility(
            &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
            pl as u64,
        );
        crate::tech_tree::host::ee_gamecpp_tech_update_interface(
            crate::tech_tree::objects::player_tree(pl) as *mut std::ffi::c_void,
            true,
        );
        ui_post_update_background();
        owner.shared().camera.set_following(false);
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
        super::human_set_name(old, old_name);
    }
    super::str_free(old_name);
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

/// Project the screen point onto the orthographic view plane. Both axes
/// scale with the horizontal half-width, including on non-square displays.
pub(crate) fn screen_to_world(vp: &ee_render::geval::viewport::GeViewport, [px, py]: [f32; 2]) -> [f32; 3] {
    let scale = 1.0f32 / vp.half_width;
    let ortho = vp.orthographic_rectangle;
    let size = (ortho.right - ortho.left) * 0.5;
    let x = (px - vp.x_center) * scale;
    let y = (py - vp.y_center) * scale;
    [x * size, 0.0, -(y * size)]
}

fn dump_file_bytes(file: P, bytes: &[u8]) {
    // SAFETY: `file` is a live `FSFileSpec*`
    let fp = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(file, 0).stream;
    if !fp.is_null() {
        super::fwrite_bytes(fp as usize, bytes);
    }
}

fn delete_environment(w: P) {
    super::delete_environment(wf(w).mEnvironmentManager as P);
}

fn ui_post_update_background() {
    if let Some(ui) = crate::screens::ui_objects::ui() {
        ui.posts.background_media();
    }
}

fn ui_post_pause_information(paused: bool) {
    crate::screens::ui_objects::UiSignal::PauseInformation(paused).post();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_projection_centers_the_view_and_inverts_vertical_motion() {
        let vp = ee_render::geval::viewport::GeViewport {
            x_center: 512.0,
            y_center: 384.0,
            half_width: 512.0,
            orthographic_rectangle: ee_base::math::types::GeRectangle {
                left: -16.0,
                right: 48.0,
                top: -8.0,
                bottom: 8.0,
            },
            ..Default::default()
        };
        assert_eq!(screen_to_world(&vp, [512.0, 384.0]), [0.0; 3]);
        assert_eq!(screen_to_world(&vp, [256.0, 128.0]), [-16.0, 0.0, 16.0]);
        assert_eq!(screen_to_world(&vp, [1024.0, 768.0]), [32.0, 0.0, -24.0]);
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
    pub fn prepare_and_apply_pending(shared: &ee_sim::world::game_hooks::SharedWorld) {
        #[cfg(not(test))]
        crate::sim_world::WorldScope::with_current(|scope| {
            use crate::gamecpp::scenario_host::Game;
            let view = scope.view().expect("live scenario world");
            ee_sim::scenario::entry::prepare_and_apply_pending::<Game>(
                view,
                scope.owner.expect("live scenario owner"),
                shared,
                !crate::screens::ui_objects::in_scenario_editor(),
            );
        });
        #[cfg(test)]
        {
            let _ = shared;
            panic!("no scenario manager in the tests")
        }
    }
    pub fn end_cinematic() {
        #[cfg(not(test))]
        crate::sim_world::WorldScope::with_current(|scope| {
            let view = scope.view().expect("live scenario world");
            ee_sim::scenario::entry::with_current_round::<crate::gamecpp::scenario_host::Game>(
                scope.owner.expect("live scenario owner"),
                view,
                |host| ee_sim::scenario::cinematic::end_cinematic(host),
            );
        });
        #[cfg(test)]
        panic!("no scenario manager in the tests")
    }
}

/// `EEWorld::SetCalamityHelper` (0x13c1ad): the old chunk deleted unless it is the new one.
fn set_calamity_helper(w: P, helper: P) {
    if helper != wf(w).mCalamityHelper as P {
        super::persist_parts::delete_calamities(wf(w).mCalamityHelper as P);
        wf(w).mCalamityHelper = helper as *mut _;
    }
}
