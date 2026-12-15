//! The cheat codes' host (game core lane, round 10, lane D; was EECheatCodes.cpp's `EECheatHostOp`, `EECheatAction`
//! and `EECheatKill`, and EEAppCaptureWorld.cpp's cheat sweep host): ee_sim app cheats.rs's [`CheatHost`] over
//! one-statement cases of EECheatCodes.cpp's `EECore10OpD4` ([`super::EeGameCpp`]'s `Dc` ops): the strings, the chat
//! log (and its CHLS record), the camera's goto and find, and each cheat's walk over a player's units.
//!
//! Simulation code (RUST_PLAN 2.1): the walks visit the player's unit list in its order, each unit's next read after
//! its body as the C++ did; the research loop counts down with the C++'s `long`.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use crate::gamecpp::pobj;
use std::ffi::CString;

use ee_base::math::types::Ge3DPoint;
use ee_sim::app::capture::Recording;
use ee_sim::app::cheats::{CheatAction, CheatHost, EeAppCheats};
use ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};

use crate::app::cheat_capture::{capture_cheat_sweep, CheatCall, CheatSweepHost};

use super::P;

/// `kUnitCategoryResource`, `kTechEpochPrehistoric`.
const CATEGORY_RESOURCE: u32 = 1;
const EPOCH_PREHISTORIC: i32 = 0;

fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    crate::gamecpp::records::un(u)
}

fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as uf
    crate::gamecpp::records::cx(cx)
}

fn stats<'a>(u: P) -> &'a EeUnitsUnitClassUpgradeFields {
    crate::gamecpp::records::stats(ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(u).mStats))
}

fn class_of<'a>(u: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: the unit's class record, as uf
    crate::gamecpp::records::uc(crate::gamecpp::records::unit_class(u))
}

/// The units of a player's list, each one's next read after the body ran.
fn each_unit(pl: P, mut body: impl FnMut(P)) {
    let mut u = pobj(pl).mFirstUnit.raw();
    while u != 0 {
        body(u);
        u = crate::gamecpp::records::unit_next(u);
    }
}

/// `RTSPlayer::KillUnit(unit, false)`.
fn player_kill_unit(pl: P, u: P) {
    #[cfg(not(test))]
    ee_sim::units::player_units::kill_unit(pl as u64, u as u64, false);
    #[cfg(test)]
    let _ = (pl, u);
}

/// `gCommunications->GetIsMultiplayerSession()`.
pub(crate) fn multiplayer_session() -> bool {
    super::net::present()
        && super::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::IsMultiplayerSession) != 0
}

/// `upgrade->mImprovement.GetLevel(j)`.
pub(crate) fn upgrade_level(upgrade: P, j: usize) -> i32 {
    // SAFETY: a live upgrade's sixteen levels
    super::records::at_head_mut::<ee_sim::world::UnitClassUpgrade>(upgrade, 0).levels()[j]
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
    let mut next = 0;
    while let Some(slot) = ee_sim::units::player_upgrades::next_research_class(pl as u64, next) {
        next = slot.index + 1;
        let i = slot.index as i32;
        let class = slot.class as P;
        let upgrade = slot.upgrade as P;
        if upgrade != 0 {
            for j in 0..0x10i64 {
                let Some(refs) = super::msg_direct::player_refs(pl) else { continue };
                if !refs.economy(|e| e.can_improve(i as u32, j as i32, None)) {
                    continue;
                }
                let max = (crate::gamecpp::records::improvements(class).mMaxLevel as i64) as i32;
                let mut n = max.wrapping_sub(upgrade_level(upgrade, j as usize) as i32).wrapping_add(1);
                while n != 0 {
                    refs.economy(|e| e.apply(i as i32, j as i32, false));
                    n = n.wrapping_sub(1);
                }
            }
        }
        // SAFETY: the player's live queued improvements
        let queued = &mut super::records::pl_fields_mut(pl).mQueued;
        queued.erase(i as u32);
    }
}

/// One cheat's work for a player (below the player count).
fn action(action: CheatAction, player: u32) {
    let pl = crate::gamecpp::records::g_player(player as usize);
    match action {
        CheatAction::Kill { all } => kill(pl, all),
        CheatAction::Explore => ee_sim::units::tile_sight_host::explore_unseen(pl as u64),
        CheatAction::MakeVisible => {
            // the message that makes the whole world visible, from the local player only
            if pl == crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize {
                let message =
                    super::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageMakeWorldVisible as u8, &[]);
                // SAFETY: the player's record
                crate::lle::nemsg::set_originating_slot(message, super::records::pl_rts_mut(pl).mSlot);
                super::net::global().local_input(message, 0xff);
            }
        }
        CheatAction::ResearchAll => research_all(pl),
        CheatAction::AdvanceEpoch(epoch) => {
            if epoch < ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32
                && epoch > EPOCH_PREHISTORIC
                && epoch > crate::tech_tree::objects::current_epoch(crate::tech_tree::objects::player_tree(pl)) as i32
            {
                crate::tech_tree::host::Game.tree(crate::tech_tree::objects::player_tree(pl)).set_epoch(epoch as i32);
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
                ee_sim::units::eu_body::game::set_hit_points(u as u64, stats(u).mMaxHitPoints as i64);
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
            let commandable = super::records::at_head_mut::<u8>(std::ptr::addr_of_mut!(c.mIsCommandable) as P, 0);
            if c.mFlightTime == 0 && *commandable != 0 && *commandable != 1 {
                *commandable = 1;
            }
            if c.mFlightTime != stats(u).mFlightTime {
                c.mFlightTime = stats(u).mFlightTime;
            }
        }),
        CheatAction::ToggleInstantBuild => {
            // SAFETY: the player's record
            let f = crate::gamecpp::records::pl_fields_mut(pl);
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
            let f = crate::gamecpp::records::saved(pl);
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
struct Host<'a>(Option<&'a Recording>);

impl CheatHost for Host<'_> {
    fn string(&mut self, id: u32) -> Vec<u8> {
        let s = super::OwnedPtr::new(super::str_new(), super::str_free);
        super::wstr::resource(s.0, id as i32 as i64);
        super::wstr::bytes(s.0).to_vec()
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
        if let Some(recording) = self.0 {
            crate::app::world_capture::ee_app_capture_cheat_list(recording, &line);
        }
    }
    fn goto(&mut self, x: f32, y: f32) {
        // the camera to the map's closest tile of the point
        let point = Ge3DPoint::new(x, y, 0.0);
        let map = super::map::world_map();
        let (tx, ty) = if map != 0 { super::rast::terrain_of(map).closest_tile_to_point(point) } else { (0, 0) };
        if map != 0 && { super::map::map_tile(map, tx as i64, ty as i64) != 0 } {
            camera_to(tx as f32, ty as f32);
        }
    }
    fn find(&mut self, id: u32) {
        // the camera to the unit's tile
        let u = crate::rts::world::g_world_unit(id);
        if u != 0 {
            // SAFETY: the live unit's RTS record (at its head's offset)
            let r = &*super::records::un_rts_mut(u);
            camera_to(r.mTileX as f32, r.mTileY as f32);
        }
    }
    fn action(&mut self, action: CheatAction, player: u32) {
        self::action(action, player);
    }
}

/// `EECheatCodes()`: the table from the string resources.
pub fn ee_gamecpp_cheats_new() -> *mut EeAppCheats {
    Box::into_raw(Box::new(EeAppCheats::new(&mut Host(None))))
}

/// `ApplyCheatCode(code, player, parameter)`.
///
/// # Safety
/// `cheats` came from [`ee_gamecpp_cheats_new`] and is live.
pub fn ee_gamecpp_cheats_apply(cheats: &EeAppCheats, code: i32, player: i32, parameter: i32, recording: &Recording) {
    cheats.apply(&mut Host(Some(recording)), code, player, parameter);
}

/// Parse the screen text up to the first terminator, preserving the original
/// parameter when the line does not provide a number.
pub(crate) fn parse(text: &[u8], code: &mut i32, parameter: &mut i32) {
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
    super::records::ref_of(game_cheats()).parse(&mut Host(None), text, code, parameter);
}

// ---- the app profile's cheat sweep's C++ calls (TEST ONLY: ee_game app cheat_capture.rs)

/// `gCheatCodes->mRust` (EECheatCodes has no vtable: its first member).
pub(crate) fn game_cheats() -> *const EeAppCheats {
    // SAFETY: the cheat codes global (made at start-up) and its first member
    *super::records::at_head_mut::<*const EeAppCheats>(super::globals::get!(gCheatCodes) as usize, 0)
}

struct SweepHost<'a>(&'a Recording);

impl CheatSweepHost for SweepHost<'_> {
    fn recording_active(&self) -> bool {
        self.0.active()
    }

    fn record(&mut self, tag: u32, bytes: &[u8]) {
        self.0.commit(tag, bytes);
    }

    fn parse(&mut self, line: &str) -> (i32, i32) {
        let (mut code, mut parameter) = (0i32, 0i32);
        parse(line.as_bytes(), &mut code, &mut parameter);
        (code, parameter)
    }

    fn apply(&mut self, cheat: CheatCall) {
        ee_gamecpp_cheats_apply(
            super::records::ref_of(game_cheats()),
            cheat.code,
            cheat.player,
            cheat.parameter,
            self.0,
        );
    }

    fn set_enabled(&mut self, on: bool) -> bool {
        std::mem::replace(&mut super::records::g_fields().mCheatsEnabled, on)
    }

    fn levels(&mut self, player: u64, index: u32) -> Option<Option<[i32; 16]>> {
        let pl = player as P;
        if index as i64 >= ee_sim::units::player_upgrades::slots(pl as u64) as i64 {
            return None;
        }
        let upgrade = ee_sim::units::player_upgrades::at(pl as u64, index as usize) as P;
        if upgrade == 0 {
            return Some(None);
        }
        let mut out = [0i32; 16];
        for (j, slot) in out.iter_mut().enumerate() {
            *slot = upgrade_level(upgrade, j);
        }
        Some(Some(out))
    }

    fn camera(&mut self) -> [f32; 3] {
        let location = super::camera_io::location();
        [location.x, location.y, location.z]
    }
}

/// EE-SIM --app-sweep's cheats (TEST ONLY: CHET, CHEF), when there are cheat codes.
pub fn ee_gamecpp_capture_cheat_sweep(world: Option<ee_sim::world::WorldView<'_>>, recording: &Recording) {
    if !recording.active() || !crate::gamecpp::globals::have!(gCheatCodes) {
        return;
    }
    capture_cheat_sweep(&mut SweepHost(recording), world);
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
    fn host_string_reads_rust_resource_table() {
        assert!(!Host(None).string(1).is_empty());
    }

    #[test]
    fn no_communications_is_no_multiplayer_session() {
        assert!(!Host(None).multiplayer());
    }
}
