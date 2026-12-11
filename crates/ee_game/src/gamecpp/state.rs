//! The game state's own bodies (was EEGameState.cpp, 0x1304e4..0x131b7c): `Create` (a saved game, a scenario or a
//! campaign scenario loaded, or the players, teams, managers and random map of a new game made from the options),
//! `Init`, `Clear`, `Reset`, `RepairRestorables` and the two manager setters. Each C++ call or member is a case of
//! EEGameState.cpp's `EEGameStateOp` ([`super::EeGameCpp`]); EEGameState's methods forward here.
//!
//! The state's pointers and scalars from `mMap` to `mRevealMap` are read and written in place ([`EeGameStateTail`]).

#![allow(non_snake_case)]
// the C++'s own casts and loops, kept as written
#![allow(clippy::unnecessary_cast, clippy::needless_range_loop, clippy::bool_comparison)]

use crate::gamecpp::{cpf, pobj};
use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_sim::units::player_lists::{player_list, EE_UNITS_LISTS_ALLIES};
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};

use super::global_objects as gobj;
use super::wstr;
use super::P;

/// The game state's three pointer lists (were `EEGameState::mPlayers`, `mLoadedPlayers` and `mRestorables`, standard
/// vectors; game core round 16). One game state (gGameState), so one set.
#[derive(Default)]
struct Lists {
    /// the players by id (Create, the loaded game's; NULL slots between)
    players: Vec<P>,
    /// a loaded game's players past the slots (deleted by StartGame)
    loaded: Vec<P>,
    /// the loaded objects whose pointers StartGame repairs, in load order
    restorables: Vec<Restorable>,
}

/// A loaded object whose pointers StartGame repairs: the effect manager (`EEEffectManager*`; its Rust object's
/// repair), the environment manager (`EEEnvironmentManager*`; no vtable since game core round 24: its RepairPointers
/// is [`super::weather::ee_gamecpp_env_repair`]), the saved calamities (`EEPCalamityHelper`, no vtable since player/tech round 9: its
/// RepairPointers is [`super::persist_parts::ee_gamecpp_pch_repair`]) or a doppelganger (no `FSRestorable` since
/// units round 19, repaired by its kind: ee_sim units dop_calls.rs).
#[derive(Clone, Copy)]
enum Restorable {
    Effects(P),
    Environment(P),
    Calamities(P),
    Doppelganger(ee_sim::ids::DoppelgangerId),
}

static LISTS: std::sync::Mutex<Lists> =
    std::sync::Mutex::new(Lists { players: Vec::new(), loaded: Vec::new(), restorables: Vec::new() });

fn lists<R>(f: impl FnOnce(&mut Lists) -> R) -> R {
    f(&mut LISTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `mPlayers.size()` (`GetNumPlayers`).
pub fn players_len() -> usize {
    lists(|l| l.players.len())
}

/// `mPlayers[i]` (NULL past the end).
pub fn player(i: usize) -> P {
    lists(|l| l.players.get(i).copied().unwrap_or(0))
}

/// `mPlayers.resize(n)` (new slots NULL).
pub fn players_resize(n: usize) {
    lists(|l| l.players.resize(n, 0));
}

/// `mPlayers[i] = pl`.
pub fn player_set(i: usize, pl: P) {
    lists(|l| l.players[i] = pl);
    #[cfg(not(test))]
    if let Some(id) = ee_sim::ids::PlayerId::from_index(i) {
        crate::sim_world::with_world_mut(|w| w.stage_player(id, pl));
    }
}

/// `mLoadedPlayers.push_back(pl)`.
pub fn loaded_push(pl: P) {
    lists(|l| l.loaded.push(pl));
}

/// `mLoadedPlayers.size()`.
pub fn loaded_len() -> usize {
    lists(|l| l.loaded.len())
}

/// `mLoadedPlayers[i]` (NULL past the end).
pub fn loaded(i: usize) -> P {
    lists(|l| l.loaded.get(i).copied().unwrap_or(0))
}

/// `mRestorables.push_back(m)` for the loaded effect manager (`m` an `EEEffectManager*`).
pub fn restorable_push_effects(manager: P) {
    lists(|l| l.restorables.push(Restorable::Effects(manager)));
}

/// `mRestorables.push_back(m)` for the loaded environment manager (`m` an `EEEnvironmentManager*`).
pub fn restorable_push_environment(manager: P) {
    lists(|l| l.restorables.push(Restorable::Environment(manager)));
}

/// The loaded calamity helper among the restorables (its place in the load order).
pub fn restorable_push_calamities(helper: P) {
    lists(|l| l.restorables.push(Restorable::Calamities(helper)));
}

/// `mRestorables.push_back(d)` for a loaded doppelganger (`d` an `EEDoppelganger*`).
pub fn ee_gamecpp_state_doppelganger_push(doppelganger: ee_sim::ids::DoppelgangerId) {
    lists(|l| l.restorables.push(Restorable::Doppelganger(doppelganger)));
}

/// `gGameState.GetPlayer(i)` (CreateMiniMap's local player).
pub fn ee_gamecpp_state_player(i: i32) -> *mut c_void {
    player(i as usize) as *mut c_void
}

/// `EEGameState`'s plain members (its record, ee_sim records.rs).
pub(crate) use ee_sim::records::EeGameStateFields as EeGameStateTail;

/// `kSlotNone`, `kSlotServer`.
const ST_SLOT_NONE: u8 = 0xff;
const ST_SLOT_SERVER: u8 = 0xfe;
/// `IDS_LOADING_GAME`, `IDS_CREATING_WORLD`, `IDS_COMPUTER`, `keeCouldntOpenFile`, `keeslSaveGameInvalid`.
const IDS_LOADING_GAME: i64 = 30292;
const IDS_CREATING_WORLD: i64 = 30293;
const IDS_COMPUTER: i64 = 30241;
const KEE_COULDNT_OPEN_FILE: i64 = 0x1bf0;
const KEESL_SAVE_GAME_INVALID: i64 = 0x1bf1;
/// `kWorldCivilizationBuilderPoints`.
const WORLD_CIVILIZATION_BUILDER_POINTS: i64 = 76;

fn tail<'a>(st: P) -> &'a mut EeGameStateTail {
    // SAFETY: the state's members from mMap on, used before the next C++ call that changes them
    crate::gamecpp::records::state_mut(st)
}

fn opts<'a>(opt: P) -> &'a mut EeAppOptionsFields {
    // SAFETY: an EEGameOptions' plain members
    crate::gamecpp::records::opt_mut(opt)
}

fn slot_fields<'a>(slot: P) -> &'a mut EeAppOptionsPlayerFields {
    // SAFETY: an EEGameOptionsPlayer's plain members
    crate::gamecpp::records::opt_player_mut(slot)
}

fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record
    crate::gamecpp::records::pl_rts_mut(pl)
}

fn psaved<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    // SAFETY: as prts
    crate::gamecpp::records::saved(pl)
}

fn pfields<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    // SAFETY: as prts
    crate::gamecpp::records::pl_fields_mut(pl)
}

/// The options' slot `i` (an `EEGameOptionsPlayer*`).
fn opt_slot(opt: P, i: u32) -> P {
    super::global_objects::opt_slot(opt, i as u32)
}

/// `theSlot = inOptions.mPlayers[i]` (the whole slot, its name too).
fn copy_slot(dst: P, src: P) {
    super::opt_player_assign(dst, src);
}

fn player_at(_st: P, i: u32) -> P {
    player(i as usize)
}

fn player_count(_st: P) -> u32 {
    players_len() as u32
}

/// The state's `mMapCenter`.
fn center<'a>(st: P) -> &'a mut Ge3DPoint {
    // SAFETY: the state's record, used before the next C++ call
    &mut super::records::state_mut(st).mMapCenter
}

/// `gResource->GetString(keeCouldntOpenFile, outError)` then `"%s\n\"%s\""` of it and the file.
fn couldnt_open(err: P, file: P) {
    wstr::resource(err, KEE_COULDNT_OPEN_FILE);
    let mut out = wstr::bytes(err);
    out.extend_from_slice(b"\n\"");
    out.extend_from_slice(&wstr::bytes(file));
    out.push(b'"');
    wstr::assign(err, &out);
}

fn res_string_verify(dst: P, id_line: (i64, u32)) {
    if wstr::resource(dst, id_line.0) != 0 {
        ee_base::error::verify("Empire Earth.cpp", id_line.1, "GetString == keseOK");
    }
}

fn spec_set_file_w(spec: P, name: P) {
    super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(spec, 0).file.assign_bytes(wstr::obj(name).bytes());
}

fn campaign_file_name(dst: P, opt: P) {
    let mut full = b"Campaigns\\".to_vec();
    full.extend_from_slice(&wstr::bytes(opt + gobj::OPT_CAMPAIGN_NAME));
    full.extend_from_slice(wstr::narrow::obj(core::ptr::addr_of!(gobj::gCampaignExtension) as usize).bytes());
    wstr::assign(dst, &full);
}

fn campaign_load(l: &Locals, err: P) -> bool {
    super::campaign_load_file(l.campaign.0, l.campaign_file.0, err)
}

fn set_player_name_from_slot(pl: P, slot: P) {
    let names = super::records::at_head_mut::<ee_sim::units::player_objects::EeUnitsPlayerNames>(
        ee_sim::units::player_objects::names_of(pl as u64) as P,
        0,
    );
    let name_off = gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0);
    names.mName.assign_bytes(&wstr::bytes(slot + name_off));
}

/// The campaign's archive added to the data path (`theArchive.SetArchive(file)`, `AddArchive`, `EESetDataPaths`).
fn add_archive(archive: P, file: P) {
    super::archive_set(archive, file);
    #[cfg(not(test))]
    crate::screens::fs_direct::data_add_archive(archive);
    super::startup::ee_gamecpp_startup_set_data_paths();
}

/// EEGameState::Init: the settings' defaults (normal speed and zoom, no map, managers, teams or loaded players, a
/// fresh checksum).
pub fn ee_gamecpp_state_init(st: *mut c_void) {
    let st = st as P;
    let t = tail(st);
    if t.mLock.is_null() {
        // the state's read-write lock, made once (TSLockable's constructor until LLE/UI round 13)
        if let Ok(lock) = ee_base::ts::EeTsLock::create(&ee_base::ts::PlatHost) {
            t.mLock = Box::into_raw(lock).cast();
        }
    }
    t.mGameSpeed = 1.0;
    t.mMap = core::ptr::null_mut();
    t.mZoom = 1.0;
    t.mScenarioManager = core::ptr::null_mut();
    t.mEnvironmentManager = core::ptr::null_mut();
    t.mEffectManager = core::ptr::null_mut();
    t.mCalamityHelper = core::ptr::null_mut();
    t.mLocalPlayer = 0;
    t.mRandomSeed = 0;
    t.mMajorVersion = 0;
    t.mMinorVersion = 0;
    t.mTimeOfDay = 0.35;
    t.mNumPlayersMade = 3;
    t.mC4FA = 0;
    t.mB4FB = false;
    t.mIsLoadedGame = false;
    t.mInScenarioEditor = false;
    t.mTeamsLocked = true;
    t.mUnitImprovementsAllowed = true;
    t.mUsingCarbon = false;
    t.mRevealMap = false;
    t.mB501 = false;
    t.mTownIDCounter = 0;
    t.mHerdIDCounter = 0;
    super::teams::state_clear();
    lists(|l| l.loaded.clear());
    let c = *super::records::at_head_mut::<*mut ee_base::error::checksum::EeErrorChecksum>(st, gobj::STATE_CHECKSUM);
    let c = super::records::at_head_mut::<ee_base::error::checksum::EeErrorChecksum>(c as P, 0);
    c.clear();
    c.verbose = false;
}

/// EEGameState::Reset: the map, the managers and the player list forgotten (not deleted).
pub fn ee_gamecpp_state_reset(st: *mut c_void) {
    let st = st as P;
    let t = tail(st);
    t.mMap = core::ptr::null_mut();
    t.mScenarioManager = core::ptr::null_mut();
    t.mEnvironmentManager = core::ptr::null_mut();
    t.mEffectManager = core::ptr::null_mut();
    lists(|l| l.players.clear());
    tail(st).mCalamityHelper = core::ptr::null_mut();
}

/// EEGameState::Clear: the map, the scenario, effect, calamity and weather managers and every player deleted, then
/// the state's defaults (Init) and Reset.
pub fn ee_gamecpp_state_clear(st: *mut c_void) {
    let st = st as P;
    super::app_direct_ops::st_delete_map(tail(st).mMap as P);
    tail(st).mMap = core::ptr::null_mut();
    super::app_direct_ops::st_delete_scenario(tail(st).mScenarioManager as P);
    tail(st).mScenarioManager = core::ptr::null_mut();
    super::app_direct_ops::st_delete_effects(tail(st).mEffectManager as P);
    tail(st).mEffectManager = core::ptr::null_mut();
    super::persist_parts::delete_calamities(tail(st).mCalamityHelper as P);
    tail(st).mCalamityHelper = core::ptr::null_mut();
    super::delete_environment(tail(st).mEnvironmentManager as P);
    tail(st).mEnvironmentManager = core::ptr::null_mut();
    lists(|l| l.restorables.clear());
    let mut i: u32 = 0;
    while i < player_count(st) {
        super::player_alloc::delete(player_at(st, i));
        i += 1;
    }
    lists(|l| l.players.clear());
    ee_gamecpp_state_init(st as *mut c_void);
    ee_gamecpp_state_reset(st as *mut c_void);
}

/// EEGameState::RepairRestorables: every restorable repairs its pointers with the loaded save's versions.
pub fn ee_gamecpp_state_repair_restorables(st: *mut c_void) {
    let st = st as P;
    let mut i = 0;
    while let Some(r) = lists(|l| l.restorables.get(i).copied()) {
        let t = tail(st);
        let (major, minor) = (t.mMajorVersion, t.mMinorVersion);
        match r {
            Restorable::Effects(m) => {
                // SAFETY: a loaded EEEffectManager: its one member, mRust, at offset 0 (no vtable)
                let rust =
                    *super::records::at_head_mut::<*mut ee_render::gfx::ffi_manager::EeGfxEffectManager>(m as usize, 0);
                ee_render::gfx::ffi_manager::ee_gfx_manager_repair(rust);
            }
            Restorable::Environment(m) => {
                super::weather::ee_gamecpp_env_repair(m as *mut c_void);
            }
            Restorable::Calamities(helper) => {
                super::persist_parts::pch_repair(helper);
            }
            Restorable::Doppelganger(r) => {
                ee_sim::units::dop_calls::ee_units_dop_call(
                    ee_sim::units::dop_calls::EE_UNITS_DC_REPAIR_POINTERS,
                    r.to_raw(),
                    std::ptr::null_mut(),
                    major as i64,
                    minor as i64,
                );
            }
        }
        i += 1;
    }
}

/// EEGameState::SetCalamityHelper: the old helper reset and deleted (unless it is the new one).
pub fn ee_gamecpp_state_set_calamity_helper(st: *mut c_void, helper: *mut c_void) {
    let st = st as P;
    let old = tail(st).mCalamityHelper as P;
    if helper as usize == old {
        return;
    }
    super::persist_parts::delete_calamities(old);
    tail(st).mCalamityHelper = helper as *mut _;
}

/// EEGameState::SetEnvironmentManager: the old manager deleted.
pub fn ee_gamecpp_state_set_environment(st: *mut c_void, manager: *mut c_void) {
    let st = st as P;
    super::delete_environment(tail(st).mEnvironmentManager as P);
    tail(st).mEnvironmentManager = manager as *mut _;
}

/// Not in the original (PR #4): the campaign archive keeps its scenarios under
/// `Scenarios\<prefix><name>`, and the map type is the file name the scenario intro form found; a scenario that is
/// also extracted on disk loses that directory, so the archive's lookup by the bare map type misses. Retried with
/// `Scenarios\` in front.
fn find_archived_scenario(opt: P, file: &mut P) {
    let path = super::OwnedPtr::new(super::str_new(), super::str_free);
    let map = wstr::bytes(opt + gobj::OPT_MAP_TYPE);
    wstr::assign(path.0, &[b"Scenarios\\".as_slice(), &map].concat());
    super::app_direct_ops::data_path_find_file(path.0, file);
}

/// The saved game, scenario or campaign scenario of the options loaded (`inOptions.mLoadType` 1, 2, 4).
fn create_loaded(st: P, opt: P, err: P, file: &mut P, l: &Locals) -> bool {
    crate::screens::ui_objects::ui_set_load_progress(0.1);
    crate::screens::ui_objects::ui_set_loading_text(IDS_LOADING_GAME as i32);
    super::set_volume_startup(*file);
    let map_type = opt + gobj::OPT_MAP_TYPE;
    if opts(opt).mLoadType == 2 {
        super::set_directory_startup(*file, b"data\\Saved Games\\");
        spec_set_file_w(*file, map_type);
    } else if opts(opt).mLoadType == 4 {
        super::file_spec_delete(*file);
        *file = 0;
        let error = super::app_direct_ops::data_path_find_file(map_type, file);
        if error != 0 {
            campaign_file_name(l.campaign_file.0, opt);
            if campaign_load(l, err) {
                let mut archive_file: P = 0;
                let error = super::app_direct_ops::data_path_find_file(l.campaign_file.0, &mut archive_file);
                if error == 0 {
                    add_archive(l.archive.0, archive_file);
                    super::file_spec_delete(archive_file);
                    super::file_spec_delete(*file);
                    *file = 0;
                    super::app_direct_ops::data_path_find_file(map_type, file);
                    if *file == 0 {
                        find_archived_scenario(opt, file);
                    }
                } else {
                    couldnt_open(err, l.campaign_file.0);
                }
            } else {
                couldnt_open(err, l.campaign_file.0);
            }
        }
    } else {
        super::set_directory_startup(*file, b"data\\Scenarios\\");
        spec_set_file_w(*file, map_type);
    }
    let mut result = false;
    let error = if *file != 0 { super::db_text::file_open_read(*file) as i32 } else { 9 };
    if error == 0 {
        if super::persist_save::ee_gamecpp_ps_validate(*file as *mut c_void, err as *mut c_void) {
            // (EEGameStateLoader(&gGameState).Load(*file))
            let game_state = super::global_objects::gGameState.as_mut_ptr().cast::<c_void>();
            if super::persist_save::ee_gamecpp_loader_load(game_state, *file as *mut c_void) {
                result = true;
            } else {
                res_string_verify(err, (KEESL_SAVE_GAME_INVALID, 759));
            }
        }
    } else {
        res_string_verify(err, (KEE_COULDNT_OPEN_FILE, 765));
    }
    if !result {
        return result;
    }
    let mine = crate::gamecpp::records::state_options_ptr(st);
    if opts(opt).mLoadType == 2 {
        if wstr::len(mine + gobj::OPT_CAMPAIGN_NAME) > 0 && opts(mine).mCampaignChecksum > 0 {
            campaign_file_name(l.campaign_file.0, mine);
            if campaign_load(l, err) {
                super::file_spec_delete(*file);
                *file = 0;
                if super::app_direct_ops::data_path_find_file(l.campaign_file.0, file) == 0 {
                    add_archive(l.archive.0, *file);
                } else {
                    result = false;
                    couldnt_open(err, l.campaign_file.0);
                }
            } else {
                couldnt_open(err, l.campaign_file.0);
                result = false;
            }
        }
    } else if opts(opt).mLoadType == 4 {
        if !super::options::ee_gamecpp_options_campaign_map_name(opt as *mut c_void, l.map_name.0 as *mut c_void) {
            wstr::assign(l.map_name.0, b"");
        }
        opts(mine).mCampaignChecksum = opts(opt).mCampaignChecksum;
        wstr::assign_from(mine + gobj::OPT_CAMPAIGN_NAME, opt + gobj::OPT_CAMPAIGN_NAME);
        wstr::assign_from(mine + gobj::OPT_SCENARIO_NAME, opt + gobj::OPT_SCENARIO_NAME);
        wstr::assign_from(mine + gobj::OPT_MAP_NAME, l.map_name.0);
        opts(mine).mIsScenarioGame = true;
        opts(mine).mDifficulty = opts(opt).mDifficulty;
    } else {
        opts(mine).mIsScenarioGame = true;
        let mut player_index: u32 = 1;
        for i in 0..16 as u32 {
            copy_slot(l.slot.0, opt_slot(opt, i));
            let kind = slot_fields(l.slot.0).mType;
            if kind != 1 && kind != 2 {
                continue;
            }
            let mut k = player_index - 1;
            while k < 16 && k != 0 && slot_fields(opt_slot(mine, k)).mB36 {
                k += 1;
            }
            player_index = k + 1;
            let pl = player_at(st, player_index);
            if crate::gamecpp::records::player_is_human(pl) {
                set_player_name_from_slot(pl, l.slot.0);
            } else {
                set_player_name_from_slot(pl, l.slot.0);
                cpf(pobj(pl).mComputerPlayer.raw()).mReplaceOnLoad = true;
            }
            copy_slot(l.other.0, opt_slot(mine, i));
            slot_fields(l.other.0).mType = slot_fields(l.slot.0).mType;
            super::server_direct::player_name_copy(l.other.0, l.slot.0);
            copy_slot(opt_slot(mine, i), l.other.0);
            player_index += 1;
        }
    }
    result
}

/// A new game's players, teams, managers and (for a random map) map made from the options (`mLoadType` 0, 3).
fn create_new(st: P, opt: P, l: &Locals) {
    crate::screens::ui_objects::ui_set_load_progress(0.1);
    crate::screens::ui_objects::ui_set_loading_text(IDS_CREATING_WORLD as i32);
    let mut used = [false; 16];
    for i in 0..16 as u32 {
        copy_slot(l.slot.0, opt_slot(opt, i));
        if slot_fields(l.slot.0).mType == 1 {
            if let Some(u) = used.get_mut(slot_fields(l.slot.0).mColor as usize) {
                *u = true;
            }
        }
    }
    players_resize(1);
    tail(st).mNumPlayersMade = 1;
    let mut world_name = ee_base::ustring::EeUWideStringObj::from_bytes(b"World");
    player_set(0, super::player_alloc::new(super::player_alloc::NewKind::Human, &world_name as *const _ as P, 0));
    wstr::free_wide(&mut world_name);
    let mut player_id: u32 = 1;
    let mut color: u32 = 0;
    let mut engines = [-1 as i32; 16];
    for i in 0..16 as u32 {
        copy_slot(l.slot.0, opt_slot(opt, i));
        let kind = slot_fields(l.slot.0).mType;
        if kind != 1 && kind != 0 && kind != 2 {
            continue;
        }
        let pl;
        if kind == 0 {
            while used.get(color as usize).copied().unwrap_or(false) {
                color += 1;
            }
            slot_fields(l.slot.0).mColor = color;
            color += 1;
            super::wstr::resource(l.computer_name.0, IDS_COMPUTER as i32 as i64);
            let computer =
                super::player_alloc::new(super::player_alloc::NewKind::Computer, l.computer_name.0, player_id as u32);
            let seed = super::records::user_interface().mRandomSeed as i64;
            // (the C++'s `unsigned long` arguments and result)
            let [engine, seed, slot, id] =
                [slot_fields(l.slot.0).mEngine as i64, seed, i as i64, player_id as i64].map(|v| v as u32 as u64);
            let choice = crate::cp_engine::ee_cp_engine_resolve(engine, seed, slot, id) as u32 as i64;
            crate::ai_host::engine_set(
                core::ptr::with_exposed_provenance_mut::<std::ffi::c_void>(computer as usize),
                choice as u64,
            );
            engines[i as usize] = choice as u32 as i32;
            pl = computer;
        } else {
            if kind == 2 {
                while used.get(color as usize).copied().unwrap_or(false) {
                    color += 1;
                }
                slot_fields(l.slot.0).mColor = color;
                color += 1;
            }
            pl = super::player_alloc::new(
                super::player_alloc::NewKind::Human,
                super::global_objects::opt_player_name(l.slot.0),
                player_id as u32,
            );
            if slot_fields(l.slot.0).mIsLocal {
                tail(st).mLocalPlayer = player_id as i32;
            }
            if kind == 2 {
                prts(pl).mObserverMode = true;
                prts(pl).mSeesAll = true;
                slot_fields(l.slot.0).mTeam = 0;
            }
        }
        super::set_player_color(pl, slot_fields(l.slot.0).mColor as usize);
        if opts(opt).mLoadType == 0 && !prts(pl).mObserverMode {
            let points =
                ee_data::tables::ee_data_world_entry(WORLD_CIVILIZATION_BUILDER_POINTS as u32).mLongValue as u32;
            let civ = crate::civilization::fields(ee_sim::units::player_objects::civilization_of(pl as u64) as P);
            civ.mMaxPoints = points;
            civ.mAvailablePoints = points;
        }
        pfields(pl).mMaxStartingCitizens = slot_fields(l.slot.0).mStartingCitizens as i32;
        for j in 1..6i64 {
            let amount =
                super::app_direct::resource_level_amount(opts(opt).mResources as i64 as i32 as usize, (j - 1) as usize);
            psaved(pl).mResourceCaps[(j + 1) as usize] = amount as i32;
        }
        players_resize(player_id as usize + 1);
        tail(st).mNumPlayersMade = (player_id + 1) as i32;
        player_set(player_id as usize, pl);
        player_id += 1;
    }
    let mut player_id: u32 = 1;
    for i in 0..16 as u32 {
        copy_slot(l.slot.0, opt_slot(opt, i));
        let kind = slot_fields(l.slot.0).mType;
        if kind != 1 && kind != 0 && kind != 2 {
            continue;
        }
        if slot_fields(l.slot.0).mTeam > 0 && kind != 2 {
            let mut other_id: u32 = 1;
            for j in 0..16 as u32 {
                copy_slot(l.other.0, opt_slot(opt, j));
                let other_kind = slot_fields(l.other.0).mType;
                if other_kind != 1 && other_kind != 0 && other_kind != 2 {
                    continue;
                }
                if other_kind != 2
                    && j != i
                    && slot_fields(l.other.0).mTeam == slot_fields(l.slot.0).mTeam
                    && player_at(st, player_id) != player_at(st, other_id)
                {
                    super::app_direct::set_stance(player_at(st, player_id), player_at(st, other_id), 0, false);
                }
                other_id += 1;
            }
        }
        player_id += 1;
    }
    let mut i: u32 = 0;
    while i < player_count(st) {
        let pl = player_at(st, i);
        psaved(pl).mChatType = 0;
        for ally in player_list(pl as u64, EE_UNITS_LISTS_ALLIES) {
            if crate::gamecpp::records::player_is_human(ally as P) {
                psaved(pl).mChatType = 1;
                break;
            }
        }
        i += 1;
    }
    // the speed option's factor (gameoptions.yaml speeds; an unknown option: the default speed's)
    let rules = super::options::option_rules();
    let speeds = rules.speeds.len() as u32;
    let speed = if opts(opt).mGameSpeed < speeds { opts(opt).mGameSpeed } else { rules.speed_default as u32 };
    tail(st).mGameSpeed = {
        let n = ee_data::ffi::game_rules().game_options.speeds[speed as usize].factor;
        if n.world_row < 0 {
            n.float
        } else {
            let e = ee_data::tables::ee_data_world_entry(n.world_row as u32);
            if n.world_value == 0 {
                e.mFloatValue
            } else {
                e.mFloatValue2
            }
        }
    };
    let (width, height) = super::options::ee_gamecpp_options_map_dimensions(opt as *mut c_void);
    let terrain = super::globals::get!(gDefaultTerrain);
    tail(st).mMap = super::map_more::map_new(width, height, player_count(st), terrain).cast();
    let middle = 0.5f32 + ((width + height) as u32) as f32 * 0.5f32;
    *center(st) = Ge3DPoint::new(middle, middle, 0.0);
    tail(st).mScenarioManager = super::new_scenario_manager() as *mut _;
    tail(st).mEffectManager = Box::into_raw(Box::new(ee_render::gfx::ffi_manager::ee_gfx_manager_new())).cast();
    tail(st).mCalamityHelper = super::persist_parts::new_calamities() as *mut _;
    tail(st).mEnvironmentManager = super::app_direct_ops::st_new_environment_manager() as *mut _;
    let mut i: u32 = 0;
    while i < player_count(st) {
        let pl = player_at(st, i);
        if i == 0 {
            prts(pl).mSlot = ST_SLOT_NONE;
        }
        if i == 1 {
            prts(pl).mSlot = ST_SLOT_SERVER;
        }
        i += 1;
    }
    if opts(opt).mLoadType == 0 {
        let mut rmap_players = Vec::new();
        let mut local_index: u32 = 0;
        let mut i: u32 = 0;
        while i < player_count(st) {
            let pl = player_at(st, i);
            if !prts(pl).mObserverMode {
                rmap_players.push(pl);
                if i as i32 == tail(st).mLocalPlayer {
                    local_index = (rmap_players.len() - 1) as u32;
                }
            }
            i += 1;
        }
        tail(st).mRandomSeed = super::records::user_interface().mRandomSeed as i64 as i32;
        let mut place = [0.0f32; 3];
        let (seed, map) = (tail(st).mRandomSeed, tail(st).mMap as P);
        let gen = super::wstr::obj(opt + super::global_objects::OPT_MAP_TYPE).string();
        super::rmap_host::create_random_map(
            opts(opt).mEpochStart,
            &rmap_players,
            local_index as u32,
            gen,
            seed as u32,
            map,
            &mut place,
        );
        *center(st) = Ge3DPoint { x: place[0], y: place[1], z: place[2] };
    }
    if opts(opt).mLoadType == 3 {
        tail(st).mNumPlayersMade = 3;
    }
    let mine = crate::gamecpp::records::state_options_ptr(st);
    super::options::ee_gamecpp_options_assign(mine as *mut c_void, opt as *const c_void);
    for i in 0..16 {
        // the game's options hold the engines played (a saved game shows them)
        if engines[i] >= 0 {
            slot_fields(opt_slot(mine, i as u32)).mEngine = engines[i] as u32;
        }
    }
    if opts(opt).mEpochStart == ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32 {
        // random
        // a URandomIntegers (its constructor's constants) seeded with the interface's seed (its low 32 bits)
        let mut random = ee_base::random::EeURandom {
            seed: super::records::user_interface().mRandomSeed as i64 as u32,
            multiplier: 0x343fd,
            modulus: 0x8000_0000,
            increment: 0x269ec3,
        };
        // SAFETY: our own generator
        opts(mine).mEpochStart = super::urandom_int(&mut random, 0, opts(opt).mEpochEnd as i32);
    }
    if opts(opt).mRevealMap {
        tail(st).mRevealMap = true;
    }
    if opts(opt).mLoadType == 3 {
        let (reads, writes) = crate::sim_world::held_depths();
        let suspend_write = writes > 0 && reads == 0;
        if suspend_write {
            crate::sim_world::write_unlock();
        }
        super::entry_options_write_lock(true);
        // SAFETY: the lobby's options
        let lobby = super::records::lobby_options();
        lobby.mLoadType = 1;
        let mut full = b"ScenDefault".to_vec();
        full.extend_from_slice(wstr::narrow::obj(core::ptr::addr_of!(gobj::gScenarioExtension) as usize).bytes());
        let map_type =
            super::records::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_MAP_TYPE;
        wstr::assign(map_type, &full);
        super::entry_options_write_lock(false);
        if suspend_write {
            crate::sim_world::write_lock();
        }
    }
}

/// Create's C++ locals (made before the first call, as the C++'s were).
struct Locals {
    slot: super::OwnedPtr,
    other: super::OwnedPtr,
    archive: super::OwnedPtr,
    campaign_file: super::OwnedPtr,
    map_name: super::OwnedPtr,
    computer_name: super::OwnedPtr,
    campaign: super::OwnedPtr,
}

/// EEGameState::Create: a saved game, scenario or campaign scenario loaded (the error message set on failure), or
/// the players, teams, managers and random map of a new game made; whether it succeeded.
pub fn ee_gamecpp_state_create(st: *mut c_void, opt: *mut c_void, err: *mut c_void) -> bool {
    let (st, opt, err) = (st as P, opt as P, err as P);
    let l = Locals {
        slot: super::OwnedPtr::new(super::options_player_new(), super::options_player_delete),
        other: super::OwnedPtr::new(super::options_player_new(), super::options_player_delete),
        archive: super::OwnedPtr::new(super::archive_new(), super::archive_delete),
        campaign_file: super::OwnedPtr::new(super::str_new(), super::str_free),
        map_name: super::OwnedPtr::new(super::str_new(), super::str_free),
        computer_name: super::OwnedPtr::new(super::str_new(), super::str_free),
        campaign: super::OwnedPtr::new(super::campaign_new(), super::campaign_delete),
    };
    let mut file = super::file_spec_new();
    let mut result = true;
    ee_gamecpp_state_init(st as *mut c_void);
    if crate::gamecpp::globals::have!(gPhysics) {
        crate::gamecpp::sim_calls::cu_set_pool_size(500, 40);
    }
    if opts(opt).mLoadType == 5 {
        opts(opt).mLoadType = 3;
    }
    let load_type = opts(opt).mLoadType;
    if load_type != 0 && load_type != 3 && load_type != 5 {
        result = create_loaded(st, opt, err, &mut file, &l);
    } else {
        create_new(st, opt, &l);
    }
    super::file_spec_delete(file);
    drop(l);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn the_tail_is_the_classes_order() {
        // +0x4c0..+0x502 of the 32-bit original; the pointers' and longs' widths are the platform's
        let p = std::mem::size_of::<usize>();
        let l = std::mem::size_of::<i32>();
        assert_eq!(offset_of!(EeGameStateTail, mZoom), 5 * p);
        assert_eq!(offset_of!(EeGameStateTail, mLocalPlayer), 5 * p + 12);
        assert_eq!(offset_of!(EeGameStateTail, mHerdIDCounter), 5 * p + 12 + 6 * l);
        assert_eq!(offset_of!(EeGameStateTail, mRevealMap), 5 * p + 12 + 6 * l + 10);
    }
}
