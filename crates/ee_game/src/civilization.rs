//! A player's civilization and the wonder victory (game core lane, round 10, lane D; was EECivilization.cpp's and
//! EEVCWonder.cpp's bodies): the civilization's defaults, its save and load (save 0.268's chunk, unchanged), its
//! purchases and the order a loaded civilization's upgrades apply in (ee_sim tech civilization.rs's), and the team's
//! wonder count and countdown. Each C++ call or member is a one-statement case of EECivilization.cpp's
//! `EECore10OpD5` or EEVCWonder.cpp's `EECore10OpD6` ([`crate::gamecpp::EeGameCpp`]'s `Dv`, `Dw` ops). Its own
//! module since the player/tech lane's round 1: ee/EECivilization.h, which every includer of ee/EEPlayer.h reads,
//! includes its small header (rust/game/civilization.h), not gamecpp.h.
//!
//! Simulation and save code (RUST_PLAN 2.1): the reads and writes are the C++'s overloads in its order; the points
//! are `unsigned long` and wrap as the C++'s did; the countdown is the C++'s unsigned arithmetic.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_sim::app::teams_ffi;
use ee_sim::tech::civilization::{apply_all, reapply, EE_TECH_CIV_DEFERRED_INDEX};
use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_WONDERS};

use crate::gamecpp::persistent::Pf;
use crate::gamecpp::{Owned, O, P};

/// The upgrade's attribute index bits (ee_sim tech civ.rs `LEVEL_MASK`).
const CIV_LEVEL_MASK: u32 = 0xffff;
/// `kErrorOK`; Reapply's and ApplyDeferred's failure.
const OK: i64 = 0;
const CIV_FAILED: i32 = 0xd;

pub use ee_sim::units::player_civ::EeGameCivFields;

/// The civilization `cv`'s plain members (the callers' live `EECivilization*`).
pub fn fields<'a>(cv: P) -> &'a mut EeGameCivFields {
    // SAFETY: the record is the civilization's base, at its address
    unsafe { &mut *(cv as *mut EeGameCivFields) }
}

fn available<'a>(cv: P) -> &'a mut u32 {
    &mut fields(cv).mAvailablePoints
}

fn maximum<'a>(cv: P) -> &'a mut u32 {
    &mut fields(cv).mMaxPoints
}

fn no_points_added<'a>(cv: P) -> &'a mut bool {
    &mut fields(cv).mNoPointsAdded
}

fn unchanged<'a>(cv: P) -> &'a mut bool {
    &mut fields(cv).mUnchanged
}

/// The civilization's bought upgrades, copied.
fn purchased(cv: P) -> Vec<u32> {
    fields(cv).mPurchasedUpgrades.as_slice().to_vec()
}

/// A C++ caller's upgrades (`count` of them at `items`), copied.
fn upgrades(items: *const u32, count: usize) -> Vec<u32> {
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: the caller's array of `count` upgrades
    unsafe { std::slice::from_raw_parts(items, count) }.to_vec()
}

/// The name handle's record (an `ee_uwstring_*` call's argument).
fn name(cv: P) -> *mut ee_base::ustring::EeUWideString {
    fields(cv).mName.as_ptr()
}

/// `gCivilizationManager.ApplyUpgrade(upgrade, player)`.
fn apply(upgrade: u32, player: i32) -> bool {
    #[cfg(not(test))]
    return crate::screens::civ_manager_ffi::ee_screens_civm_apply_upgrade(upgrade, player);
    #[cfg(test)]
    {
        let _ = (upgrade, player);
        false
    }
}

/// `EECivilization()`: unnamed, no points or upgrades, unchanged.
pub fn ee_gamecpp_civ_init(civilization: *mut c_void) {
    let cv = civilization as P;
    let f = fields(cv);
    if f.mName.is_null() {
        f.mName =
            ee_sim::units::player_objects::UWideStringHandle::from_ptr(ee_base::ustring::EeUWideStringObj::new().rec);
    }
    f.mName.as_obj().assign_str("");
    *available(cv) = 0;
    *maximum(cv) = 0;
    *no_points_added(cv) = true;
    *unchanged(cv) = true;
    fields(cv).mDeferredUpgrades.clear();
}

/// `AddPoints`: to both the available and the maximum points.
pub fn ee_gamecpp_civ_add_points(civilization: *mut c_void, amount: i32) {
    let cv = civilization as P;
    *available(cv) = available(cv).wrapping_add(amount as u32);
    *maximum(cv) = maximum(cv).wrapping_add(amount as u32);
    *no_points_added(cv) = false;
}

/// `Load`: the purchased upgrades, the points, the flags and the name (before 0.216 a narrow one); the first read
/// error.
pub fn ee_gamecpp_civ_load(civilization: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (cv, f) = (civilization as P, Pf(file as P));
    let mut count: u32 = 0;
    let mut r = f.read_ulong(&mut count);
    if r != OK {
        return r as i32;
    }
    let mut i: u32 = 0;
    while i < count && r == OK {
        let mut value: u32 = 0;
        r = f.read_ulong(&mut value);
        if r == OK {
            fields(cv).mPurchasedUpgrades.push(value);
        }
        i += 1;
    }
    if r != OK {
        return r as i32;
    }
    r = f.read_ulong(available(cv));
    if r != OK {
        return r as i32;
    }
    r = f.read_ulong(maximum(cv));
    if r != OK {
        return r as i32;
    }
    r = f.read_bool(no_points_added(cv));
    if r != OK {
        return r as i32;
    }
    r = f.read_bool(unchanged(cv));
    if r == OK {
        if major == 0 && minor < 0xd8 {
            let old = Owned::new(O::UStrNew, O::UStrFree);
            // SAFETY: a live string and the load's live file
            r = unsafe {
                ee_base::ustring::ee_ustring_load_file(crate::gamecpp::wstr::narrow::state(old.0), f.0 as *mut c_void)
            } as _;
            // SAFETY: the narrow string's text (`mName = (const char*)old`)
            let old_bytes = unsafe { (*(old.0 as *const ee_base::ustring::EeUStringObj)).bytes() };
            fields(cv).mName.assign_bytes(old_bytes);
        } else {
            // SAFETY: the live civilization's name, the caller's open file
            r = unsafe { ee_base::ustring::ee_uwstring_load_file(name(cv), f.0 as *mut c_void) } as i64;
        }
    }
    r as i32
}

/// `Save`: as `Load`, stopping at the first failed upgrade write; the first write error.
pub fn ee_gamecpp_civ_save(civilization: *mut c_void, file: *mut c_void) -> i32 {
    let (cv, f) = (civilization as P, Pf(file as P));
    let list = purchased(cv);
    let mut r = f.write_ulong(list.len() as u32);
    if r != OK {
        return r as i32;
    }
    for &u in &list {
        r = f.write_ulong(u);
        if r != OK {
            return r as i32;
        }
    }
    r = f.write_ulong(*available(cv));
    if r != OK {
        return r as i32;
    }
    r = f.write_ulong(*maximum(cv));
    if r != OK {
        return r as i32;
    }
    r = f.write_bool(*no_points_added(cv));
    if r != OK {
        return r as i32;
    }
    r = f.write_bool(*unchanged(cv));
    if r == OK {
        // SAFETY: the live civilization's name, the caller's open file
        r = unsafe { ee_base::ustring::ee_uwstring_save_file(name(cv), f.0 as *mut c_void) } as i64;
    }
    r as i32
}

/// A player's index (`mPlayerID`).
fn player_id(player: *mut c_void) -> i32 {
    // SAFETY: a live player's record
    unsafe { (*crate::gamecpp::records::pl_rts(player as P)).mPlayerID as i32 }
}

/// `gGameOptions.mAllowCustomCivs` (the lobby's options: off, every upgrade is affordable).
fn allow_custom() -> bool {
    // SAFETY: the lobby's options record
    crate::gamecpp::records::lobby_options().mAllowCustomCivs
}

/// `CanAfford`: whether the upgrade is affordable (always, with custom civilizations off) and its cost into
/// `out_cost` (when not null), counted against the purchased upgrades: ee_sim tech civilization.rs.
pub fn ee_gamecpp_civ_can_afford(civilization: *mut c_void, upgrade: u32, out_cost: *mut u32) -> bool {
    let cv = civilization as P;
    let list = purchased(cv);
    // SAFETY: the caller's cost or null
    let out = if out_cost.is_null() { None } else { Some(unsafe { &mut *out_cost }) };
    ee_sim::tech::civilization::ee_tech_civ_can_afford(upgrade, &list, *available(cv), allow_custom(), out)
}

/// `CanAffordAll`: every upgrade of the list (`count` at `items`) affordable in turn.
pub fn ee_gamecpp_civ_can_afford_all(civilization: *mut c_void, items: *const u32, count: usize) -> bool {
    let cv = civilization as P;
    let (bought, list) = (purchased(cv), upgrades(items, count));
    ee_sim::tech::civilization::ee_tech_civ_can_afford_all(&bought, &list, *available(cv), allow_custom())
}

/// `Buy`: an upgrade applied to a player, first paid for and recorded when buying; whether it applied.
pub fn ee_gamecpp_civ_buy(civilization: *mut c_void, upgrade: u32, player: i32, purchase: bool) -> bool {
    let cv = civilization as P;
    let mut cost: u32 = 0;
    if purchase && !ee_gamecpp_civ_can_afford(civilization, upgrade, &mut cost) {
        return false;
    }
    if purchase {
        *available(cv) = available(cv).wrapping_sub(cost);
        fields(cv).mPurchasedUpgrades.push(upgrade);
    }
    apply(upgrade, player);
    *unchanged(cv) = false;
    true
}

/// `AddUpgrades`: a list's upgrades (`count` at `items`, copied first: the list may be the civilization's own)
/// bought in turn for a player, stopping at the first that fails.
pub fn ee_gamecpp_civ_add_upgrades(
    civilization: *mut c_void,
    items: *const u32,
    count: usize,
    player: i32,
    purchase: bool,
) {
    for u in upgrades(items, count) {
        if !ee_gamecpp_civ_buy(civilization, u, player, purchase) {
            break;
        }
    }
}

/// `ApplyLevel21ToWorld`: the purchased upgrades of the deferred kind applied to player 0.
pub fn ee_gamecpp_civ_apply_level21(civilization: *mut c_void) {
    for u in purchased(civilization as P) {
        if u & CIV_LEVEL_MASK == EE_TECH_CIV_DEFERRED_INDEX {
            apply(u, 0);
        }
    }
}

/// `Reapply`: after a load the purchased upgrades applied to the player but those of the deferred kind, which wait;
/// 13 when one fails.
pub fn ee_gamecpp_civ_reapply(civilization: *mut c_void, player: *mut c_void) -> i32 {
    let (cv, player) = (civilization as P, player_id(player));
    let (applied, deferred) = reapply(&purchased(cv), |u| apply(u, player));
    for u in deferred {
        fields(cv).mDeferredUpgrades.push(u);
    }
    if applied {
        0
    } else {
        CIV_FAILED
    }
}

/// `ApplyDeferred`: the deferred upgrades applied to the player and forgotten; 13 when one fails.
pub fn ee_gamecpp_civ_apply_deferred(civilization: *mut c_void, player: *mut c_void) -> i32 {
    let (cv, player) = (civilization as P, player_id(player));
    let deferred = fields(cv).mDeferredUpgrades.as_slice().to_vec();
    if !apply_all(&deferred, |u| apply(u, player)) {
        return CIV_FAILED;
    }
    fields(cv).mDeferredUpgrades.clear();
    0
}

// ---- the wonder victory of the world's team `team` (were EEVCWonder's and EEVictoryCondition's, each team's
// condition object: its state was the team; the teams are ee_sim app teams_ffi.rs's)

/// The team's players' ids.
#[allow(clippy::unnecessary_cast)] // c_ulong is u32 on Windows, u64 on LP64
fn team_players(team: usize) -> Vec<u32> {
    teams_ffi::players(team).into_iter().map(|p| p as u32).collect()
}

/// `HasEnoughWonders`: the team's players together own as many wonders as the game needs (never when none).
pub fn ee_gamecpp_wonder_enough(team: usize) -> bool {
    let needed = crate::gamecpp::records::g_fields().mNumberOfWondersToWin;
    if needed == 0 {
        return false;
    }
    let mut count: u32 = 0;
    for id in team_players(team) {
        count = count.wrapping_add(wonder_count(crate::gamecpp::records::g_player(id as usize)));
    }
    count >= needed
}

/// The player's `GetNumWonderUnits()` (its wonders' list: ee_sim player_lists.rs).
fn wonder_count(pl: P) -> u32 {
    player_op(pl as u64, EE_UNITS_LISTS_WONDERS, ListOp::Len) as u32
}

/// The countdown's winning entry: the standing wonders (time, player) sorted, the one completing the count.
pub fn winning_entry(mut entries: Vec<(u32, u32)>, needed: u32) -> (u32, u32) {
    entries.sort();
    entries[needed as usize - 1]
}

/// The seconds left: the victory time less the seconds since the winning wonder (the C++'s unsigned arithmetic),
/// at least 0.
pub fn seconds_left(victory_time: i32, game_time: u32, built: u32) -> u32 {
    let left = (victory_time as u32).wrapping_sub(game_time.wrapping_sub(built) / 1000) as i32;
    if left <= 0 {
        0
    } else {
        left as u32
    }
}

/// `GetWonderCountdown`: the player whose wonder completes the team's count and the seconds left (NULL and 0 when
/// the team lacks the wonders).
pub fn ee_gamecpp_wonder_countdown(team: usize, out: *mut u32) -> *mut c_void {
    let needed = crate::gamecpp::records::g_fields().mNumberOfWondersToWin;
    let (winner, value) = if ee_gamecpp_wonder_enough(team) {
        let mut entries = Vec::new();
        for id in team_players(team) {
            let pl = crate::gamecpp::records::g_player(id as usize);
            let mut j: u32 = 0;
            while j < wonder_count(pl) && j < needed {
                // SAFETY: a live player
                let time = {
                    ee_sim::units::player_rest::game::ee_units_player_rest(
                        pl as *mut c_void,
                        ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_WONDER_TIME,
                        0,
                        j as i64,
                        0,
                    )
                };
                entries.push((time as i32 as u32, id));
                j += 1;
            }
        }
        let (time, player) = winning_entry(entries, needed);
        let left = seconds_left(
            ee_data::tables::ee_data_world_entry(
                ee_data::world_constants::EEWorldConstant::kWorldWonderVictoryTime as u32,
            )
            .mLongValue as i32,
            (crate::gamecpp::records::g_physics_saved().mGameTime as i64) as u32,
            time,
        );
        (crate::gamecpp::records::g_player(player as usize), left)
    } else {
        (0, 0)
    };
    // SAFETY: the caller's out value
    unsafe { *out = value };
    winner as *mut c_void
}

/// `EETeam::GetVictoryState` (`EEVCWonder`'s): 1 (won) when the team's countdown has run out, outside cinematics.
pub fn ee_gamecpp_wonder_state(team: usize) -> i32 {
    if crate::gamecpp::records::g_fields().mInCinematic {
        return 0;
    }
    let mut value: u32 = 0;
    (!ee_gamecpp_wonder_countdown(team, &mut value).is_null() && value == 0) as i32
}

/// `EEVCWonder::Load`: the wonder list of saves before 0.225, read and dropped; the first read error.
pub fn wonder_load(major: u32, minor: u32, f: Pf) -> i64 {
    let mut r = OK;
    if major == 0 && minor < 0xe1 {
        let mut count: u32 = 0;
        r = f.read_ulong(&mut count);
        for _ in 0..count {
            if r == OK {
                let mut old: u32 = 0;
                r = f.read_ulong(&mut old);
            }
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_winning_wonder_is_the_counts_by_time_then_player() {
        let entries = vec![(5000, 3), (1000, 2), (1000, 1), (9000, 2)];
        assert_eq!(winning_entry(entries.clone(), 1), (1000, 1));
        assert_eq!(winning_entry(entries.clone(), 2), (1000, 2));
        assert_eq!(winning_entry(entries, 3), (5000, 3));
    }

    #[test]
    fn the_countdown_is_unsigned_and_stops_at_zero() {
        assert_eq!(seconds_left(600, 70_000, 10_000), 540);
        assert_eq!(seconds_left(600, 700_000, 10_000), 0);
        assert_eq!(seconds_left(0, 1_000, 1_000), 0);
    }
}
