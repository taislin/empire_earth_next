//! The cheat codes' host (game core lane, round 10, lane D; was EECheatCodes.cpp's `EECheatHostOp`, `EECheatAction`
//! and `EECheatKill`, and EEAppCaptureWorld.cpp's cheat sweep host): ee_sim app cheats.rs's [`CheatHost`] over
//! one-statement cases of EECheatCodes.cpp's `EECore10OpD4` ([`super::EeGameCpp`]'s `Dc` ops): the strings, the chat
//! log (and its CHLS record), the camera's goto and find, and each cheat's walk over a player's units.
//!
//! Simulation code (RUST_PLAN 2.1): the walks visit the player's unit list in its order, each unit's next read after
//! its body as the C++ did; the research loop counts down with the C++'s `long`.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use crate::gamecpp::pobj;
use std::ffi::{c_char, c_void, CStr, CString};

use ee_base::math::types::Ge3DPoint;
use ee_sim::app::cheats::{CheatAction, CheatHost, EeAppCheats};
use ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};

use crate::app::cheat_capture::{ee_app_capture_cheat_sweep, EeAppCheatSweepHost};
use crate::app::world_capture::ee_app_capture_cheat_list;

use super::{h, Owned, O, P};
use ee_sim::units::player_econ::{EE_UNITS_ECON_APPLY_IMPROVEMENT, EE_UNITS_ECON_CAN_IMPROVE};

/// `kUnitCategoryResource`, `kTechEpochPrehistoric`.
const CATEGORY_RESOURCE: u32 = 1;
const EPOCH_PREHISTORIC: i32 = 0;

fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    unsafe { &mut *crate::gamecpp::records::un_fields(u) }
}

fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as uf
    unsafe { &mut *crate::gamecpp::records::cx_fields(cx) }
}

fn stats<'a>(u: P) -> &'a EeUnitsUnitClassUpgradeFields {
    crate::gamecpp::records::stats(ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(u).mStats))
}

fn class_of<'a>(u: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: the unit's class record, as uf
    unsafe { &*crate::gamecpp::records::uc_fields(crate::gamecpp::records::unit_class(u)) }
}

/// The units of a player's list, each one's next read after the body ran.
fn each_unit(pl: P, mut body: impl FnMut(P)) {
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        body(u);
        u = crate::gamecpp::records::unit_next(u);
    }
}

/// The C++ string's bytes.
fn text(s: &Owned) -> Vec<u8> {
    super::wstr::bytes(s.0)
}

/// `RTSPlayer::KillUnit(unit, false)`.
fn player_kill_unit(pl: P, u: P) {
    #[cfg(not(test))]
    crate::rts::units::ffi::ee_rts_player_kill_unit(pl as *mut c_void, u as *mut c_void, false);
    #[cfg(test)]
    let _ = (pl, u);
}

/// `kSightExploreUnseen` (ee/EESightCapture.h).
const SIGHT_EXPLORE_UNSEEN: u32 = 16;

/// `gWorld.mMap->ExploreUnseen(pl)`: the map's unseen tiles explored (TSGT's whole-map scope around it).
pub(crate) fn explore_unseen(pl: P) {
    crate::sight_capture::ee_app_sight_open_whole(SIGHT_EXPLORE_UNSEEN, pl as *const c_void);
    ee_sim::units::tile_sight_host::ee_units_tile_sight_map(
        super::records::g_world() as u64,
        super::map::world_map() as u64,
        1,
        pl as u64,
    );
    crate::sight_capture::ee_app_sight_close();
}

/// `gCommunications->GetIsMultiplayerSession()`.
pub(crate) fn multiplayer_session() -> bool {
    super::net::present()
        && super::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::IsMultiplayerSession) != 0
}

/// `upgrade->mImprovement.GetLevel(j)`.
pub(crate) fn upgrade_level(upgrade: P, j: usize) -> i32 {
    // SAFETY: a live upgrade's sixteen levels
    unsafe { (*(upgrade as *const ee_sim::world::UnitClassUpgrade)).levels()[j] }
}

/// A C string of the bytes up to the first NUL (what the C++'s `std::string(...).c_str()` passed on).
fn c_line(line: &[u8]) -> CString {
    let end = line.iter().position(|&b| b == 0).unwrap_or(line.len());
    CString::new(&line[..end]).unwrap_or_default()
}

/// `RevealMap`'s kill: every unit of the player (resource units emptied first); not `all`: the local player's
/// viewed unit and its active group's units are spared.
fn kill(pl: P, all: bool) {
    let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    each_unit(pl, |u| {
        let cx = crate::gamecpp::records::complex_of(u);
        if !all && pobj(current).mViewedUnit.raw() == u {
            return;
        }
        if cx != 0 {
            if all || !super::message::group_contains(pobj(current).mActiveGroup.raw(), cx) {
                crate::gamecpp::gameops_direct::un_kill(cx, &[0, 0, 0], &[]);
            }
        } else {
            if uf(u).mResourceAmount != 0 {
                uf(u).mResourceAmount = 0;
            }
            crate::gamecpp::gameops_direct::un_kill(u, &[0, 0, 0], &[]);
            if class_of(u).mCategory == CATEGORY_RESOURCE {
                player_kill_unit(crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize, u);
            }
        }
    });
}

/// `ResearchAll`: every improvement the player can still get, to the class's highest level; the queued ones dropped.
fn research_all(pl: P) {
    let classes = crate::tech_tree::objects::class_count() as i32;
    for i in 0..classes {
        let class = crate::tech_tree::objects::class_at(i as i64);
        if class == 0 {
            continue;
        }
        let upgrade = ee_sim::units::player_upgrades::at(pl as u64, i as usize) as P;
        if upgrade != 0 {
            for j in 0..0x10i64 {
                if super::msg_direct::player_econ(pl, EE_UNITS_ECON_CAN_IMPROVE, 0, i as i64, j, 0, 0.0, 0) == 0 {
                    continue;
                }
                let max = (crate::gamecpp::records::improvements(class).mMaxLevel as i64) as i32;
                let mut n = max.wrapping_sub(upgrade_level(upgrade, j as usize) as i32).wrapping_add(1);
                while n != 0 {
                    super::msg_direct::player_econ(pl, EE_UNITS_ECON_APPLY_IMPROVEMENT, 0, i as i64, j, 0, 0.0, 0);
                    n = n.wrapping_sub(1);
                }
            }
        }
        // SAFETY: the player's live queued improvements
        let queued = unsafe { &mut (*super::records::pl_fields(pl)).mQueued };
        ee_sim::units::player::ee_units_queued_op(queued, 0, i as u32, 0);
    }
}

/// One cheat's work for a player (below the player count).
fn action(action: CheatAction, player: u32) {
    let pl = crate::gamecpp::records::g_player(player as usize);
    match action {
        CheatAction::Kill { all } => kill(pl, all),
        CheatAction::Explore => explore_unseen(pl),
        CheatAction::MakeVisible => {
            // the message that makes the whole world visible, from the local player only
            if pl == crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize {
                let message =
                    super::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageMakeWorldVisible as u8, &[]);
                // SAFETY: the player's record
                crate::lle::nemsg::set_originating_slot(message, unsafe { (*super::records::pl_rts(pl)).mSlot });
                super::net::global().local_input(message as *mut c_void, 0xff);
            }
        }
        CheatAction::ResearchAll => research_all(pl),
        CheatAction::AdvanceEpoch(epoch) => {
            if epoch < ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32
                && epoch > EPOCH_PREHISTORIC
                && epoch > crate::tech_tree::objects::current_epoch(crate::tech_tree::objects::player_tree(pl)) as i32
            {
                crate::tech_tree::objects::tree_walk(
                    crate::tech_tree::objects::player_tree(pl),
                    ee_sim::tech::nodes::EeTechTreeOp::SetEpoch,
                    epoch as i32,
                    0,
                );
            }
        }
        CheatAction::RestorePower => each_unit(pl, |u| {
            let cx = crate::gamecpp::records::complex_of(u);
            if uf(u).mHitPoints > 0 && cx != 0 && cf(cx).mPowerRegenTimer > 0 && cf(cx).mPower != stats(u).mPower {
                cf(cx).mPower = stats(u).mPower;
            }
        }),
        CheatAction::Heal => each_unit(pl, |u| {
            if uf(u).mHitPoints > 0 {
                // SAFETY: a live unit
                ee_sim::units::eu_body::game::ee_units_eu_body(
                    ee_sim::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS,
                    u as *mut c_void,
                    stats(u).mMaxHitPoints as i64,
                    0,
                    0,
                );
            }
        }),
        CheatAction::Refuel => each_unit(pl, |u| {
            // living aircraft refuelled; grounded ones commandable again
            let cx = crate::gamecpp::records::complex_of(u);
            if !(uf(u).mHitPoints > 0) || cx == 0 || !(stats(u).mFlightTime > 0) {
                return;
            }
            let c = cf(cx);
            // the flag's byte as the C++ compared it (a bool other than 0 or 1)
            let commandable = std::ptr::addr_of_mut!(c.mIsCommandable) as *mut u8;
            // SAFETY: the record's byte
            unsafe {
                if c.mFlightTime == 0 && *commandable != 0 && *commandable != 1 {
                    *commandable = 1;
                }
            }
            if c.mFlightTime != stats(u).mFlightTime {
                c.mFlightTime = stats(u).mFlightTime;
            }
        }),
        CheatAction::ToggleInstantBuild => {
            // SAFETY: the player's record
            let f = unsafe { &mut *crate::gamecpp::records::pl_fields(pl) };
            f.mInstantBuild = !f.mInstantBuild;
        }
        CheatAction::EndGame { win } => {
            let local = pl == crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
            crate::physics::ee_physics_end_game(super::globals::get!(gPhysics), if win { local } else { !local });
        }
        CheatAction::AddResource(resource, amount) => {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_add_resource(
                pl as *mut std::ffi::c_void,
                resource as i32,
                amount as i32,
            );
        }
        CheatAction::ClearResource(resource) => {
            // SAFETY: the player's record
            let f = unsafe { &mut *crate::gamecpp::records::pl_saved(pl) };
            f.mResourceCaps[resource as usize] = 0;
        }
    }
}

/// The camera's location moved to (x, y) at once, following the terrain.
fn camera_to(x: f32, y: f32) {
    let mut location = super::camera_io::location();
    location.x = x;
    location.y = y;
    super::camera_io::set_location(&location, true, true);
}

/// The host: each C++ fact one case.
struct Host;

impl CheatHost for Host {
    fn string(&mut self, id: u32) -> Vec<u8> {
        let s = Owned::new(O::StrNew, O::StrFree);
        h(O::ResString, s.0, &[id as i64]);
        text(&s)
    }
    fn multiplayer(&mut self) -> bool {
        multiplayer_session()
    }
    fn cheats_enabled(&mut self) -> bool {
        super::records::g_fields().mCheatsEnabled
    }
    fn players(&mut self) -> u32 {
        super::records::g_rts().mNumPlayers
    }
    fn chat(&mut self, line: &[u8]) {
        let line = c_line(line);
        super::wstr::add_chat_text(line.as_bytes());
        // SAFETY: our C string (CHLS, TEST ONLY: ee_game app world_capture.rs)
        unsafe { ee_app_capture_cheat_list(line.as_ptr()) };
    }
    fn goto(&mut self, x: f32, y: f32) {
        // the camera to the map's closest tile of the point
        let point = Ge3DPoint::new(x, y, 0.0);
        let (mut tx, mut ty): (i32, i32) = (0, 0);
        let map = super::map::world_map();
        if map != 0 && {
            // SAFETY: the live map's mesh; our outputs
            unsafe {
                ee_render::ge::tmobj::ee_ge_tm_closest_tile_point(super::rast::mesh_of(map), &point, &mut tx, &mut ty)
            };
            super::map::map_tile(map, tx as i64, ty as i64) != 0
        } {
            camera_to(tx as f32, ty as f32);
        }
    }
    fn find(&mut self, id: u32) {
        // the camera to the unit's tile
        let u = crate::rts::world::g_world_unit(id);
        if u != 0 {
            // SAFETY: the live unit's RTS record (at its head's offset)
            let r = unsafe { &*super::records::un_rts(u) };
            camera_to(r.mTileX as f32, r.mTileY as f32);
        }
    }
    fn action(&mut self, action: CheatAction, player: u32) {
        self::action(action, player);
    }
}

/// `EECheatCodes()`: the table from the string resources.
pub fn ee_gamecpp_cheats_new() -> *mut EeAppCheats {
    Box::into_raw(Box::new(EeAppCheats::new(&mut Host)))
}

/// `ApplyCheatCode(code, player, parameter)`.
///
/// # Safety
/// `cheats` came from [`ee_gamecpp_cheats_new`] and is live.
pub unsafe fn ee_gamecpp_cheats_apply(cheats: *const EeAppCheats, code: i32, player: i32, parameter: i32) {
    // SAFETY: the function's contract
    unsafe { (*cheats).apply(&mut Host, code, player, parameter) };
}

/// `ParseCheatCode(text)`: `code` and (when the line ends in a number) `parameter`.
///
/// # Safety
/// `cheats` is live, `text` a C string, the outputs live.
pub unsafe fn ee_gamecpp_cheats_parse(
    cheats: *const EeAppCheats,
    text: *const c_char,
    code: *mut i32,
    parameter: *mut i32,
) {
    // SAFETY: the function's contract
    unsafe {
        let text = if text.is_null() { &[][..] } else { CStr::from_ptr(text).to_bytes() };
        (*cheats).parse(&mut Host, text, &mut *code, &mut *parameter);
    }
}

// ---- the app profile's cheat sweep's C++ calls (TEST ONLY: ee_game app cheat_capture.rs)

/// `gCheatCodes->mRust` (EECheatCodes has no vtable: its first member).
pub(crate) fn game_cheats() -> *const EeAppCheats {
    // SAFETY: the cheat codes global (made at start-up) and its first member
    unsafe { *(super::globals::get!(gCheatCodes) as *const *const EeAppCheats) }
}

unsafe extern "C" fn sweep_parse(_: *mut c_void, line: *const c_char, code: *mut i32, parameter: *mut i32) {
    // SAFETY: the sweep's text and outputs
    unsafe { ee_gamecpp_cheats_parse(game_cheats(), line, code, parameter) };
}

unsafe extern "C" fn sweep_apply(_: *mut c_void, code: i32, player: i32, parameter: i32) {
    // SAFETY: the game's cheats
    unsafe { ee_gamecpp_cheats_apply(game_cheats(), code, player, parameter) };
}

unsafe extern "C" fn sweep_set_enabled(_: *mut c_void, on: bool) -> bool {
    std::mem::replace(&mut super::records::g_fields().mCheatsEnabled, on)
}

unsafe extern "C" fn sweep_levels(_: *mut c_void, player: u64, index: u32, out: *mut i32) -> i32 {
    let pl = player as P;
    if index as i64 >= ee_sim::units::player_upgrades::slots(pl as u64) as i64 {
        return -1;
    }
    let upgrade = ee_sim::units::player_upgrades::at(pl as u64, index as usize) as P;
    if upgrade == 0 {
        return 0;
    }
    for j in 0..0x10 {
        // SAFETY: the sweep's 16 levels
        unsafe { *out.add(j) = upgrade_level(upgrade, j) };
    }
    1
}

unsafe extern "C" fn sweep_camera(_: *mut c_void, out: *mut f32) {
    let location = super::camera_io::location();
    // SAFETY: the sweep's three floats
    unsafe { std::ptr::copy_nonoverlapping([location.x, location.y, location.z].as_ptr(), out, 3) };
}

/// EE-SIM --app-sweep's cheats (TEST ONLY: CHET, CHEF), when there are cheat codes.
pub fn ee_gamecpp_capture_cheat_sweep() {
    if !ee_sim::app::capture::ee_app_capture_active() || !crate::gamecpp::globals::have!(gCheatCodes) {
        return;
    }
    let host = EeAppCheatSweepHost {
        ctx: std::ptr::null_mut(),
        parse: sweep_parse,
        apply: sweep_apply,
        set_enabled: sweep_set_enabled,
        levels: sweep_levels,
        camera: sweep_camera,
    };
    // SAFETY: our host, live for the call
    unsafe { ee_app_capture_cheat_sweep(&host) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_line_stops_at_its_first_nul() {
        assert_eq!(c_line(b"bam 3").as_bytes(), b"bam 3");
        assert_eq!(c_line(b"ab\0cd").as_bytes(), b"ab");
        assert_eq!(c_line(b"").as_bytes(), b"");
    }

    #[test]
    #[should_panic(expected = "no C++")]
    fn the_host_is_the_cpp() {
        Host.string(1);
    }

    #[test]
    fn no_communications_is_no_multiplayer_session() {
        assert!(!Host.multiplayer());
    }
}
