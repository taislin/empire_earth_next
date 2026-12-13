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
use crate::gamecpp::P;

/// The upgrade's attribute index bits (ee_sim tech civ.rs `LEVEL_MASK`).
const CIV_LEVEL_MASK: u32 = 0xffff;
/// `kErrorOK`; Reapply's and ApplyDeferred's failure.
const OK: i64 = 0;
const CIV_FAILED: i32 = 0xd;

pub use ee_sim::units::player_civ::EeGameCivFields;

use ee_sim::units::player_objects::{with_player_civ, with_player_civ_mut};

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
pub fn ee_gamecpp_civ_init(f: &mut EeGameCivFields) {
    if f.mName.is_null() {
        f.mName = ee_sim::wide_text::WideText::new();
    }
    f.mName.assign_str("");
    f.mAvailablePoints = 0;
    f.mMaxPoints = 0;
    f.mNoPointsAdded = true;
    f.mUnchanged = true;
    f.mDeferredUpgrades.clear();
}

/// `AddPoints`: to both the available and the maximum points.
pub fn ee_gamecpp_civ_add_points(player: u64, amount: i32) {
    with_player_civ_mut(player, |_, civ| {
        civ.mAvailablePoints = civ.mAvailablePoints.wrapping_add(amount as u32);
        civ.mMaxPoints = civ.mMaxPoints.wrapping_add(amount as u32);
        civ.mNoPointsAdded = false;
    });
}

/// `Load`: the purchased upgrades, the points, the flags and the name (before 0.216 a narrow one); the first read
/// error.
pub fn ee_gamecpp_civ_load(cv: &mut EeGameCivFields, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let f = Pf(file as P);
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
            cv.mPurchasedUpgrades.push(value);
        }
        i += 1;
    }
    if r != OK {
        return r as i32;
    }
    r = f.read_ulong(&mut cv.mAvailablePoints);
    if r != OK {
        return r as i32;
    }
    r = f.read_ulong(&mut cv.mMaxPoints);
    if r != OK {
        return r as i32;
    }
    r = f.read_bool(&mut cv.mNoPointsAdded);
    if r != OK {
        return r as i32;
    }
    r = f.read_bool(&mut cv.mUnchanged);
    if r == OK {
        let mut file = ee_base::fs::CppFile(file);
        if major == 0 && minor < 0xd8 {
            let mut old = ee_base::ustring::EeUString::new();
            r = ee_base::ustring::ustring_load(&mut old, &mut file) as i64;
            cv.mName.assign_bytes(old.as_bytes());
            old.free_buffer();
        } else {
            r = cv.mName.load(&mut file) as i64;
        }
    }
    r as i32
}

/// `Save`: as `Load`, stopping at the first failed upgrade write; the first write error.
pub fn ee_gamecpp_civ_save(cv: &EeGameCivFields, file: *mut c_void) -> i32 {
    let f = Pf(file as P);
    let list = cv.mPurchasedUpgrades.as_slice();
    let mut r = f.write_ulong(list.len() as u32);
    if r != OK {
        return r as i32;
    }
    for &u in list {
        r = f.write_ulong(u);
        if r != OK {
            return r as i32;
        }
    }
    r = f.write_ulong(cv.mAvailablePoints);
    if r != OK {
        return r as i32;
    }
    r = f.write_ulong(cv.mMaxPoints);
    if r != OK {
        return r as i32;
    }
    r = f.write_bool(cv.mNoPointsAdded);
    if r != OK {
        return r as i32;
    }
    r = f.write_bool(cv.mUnchanged);
    if r == OK {
        r = cv.mName.save(&mut ee_base::fs::CppFile(f.0 as *mut c_void)) as i64;
    }
    r as i32
}

/// `gGameOptions.mAllowCustomCivs` (the lobby's options: off, every upgrade is affordable).
pub(crate) fn allow_custom() -> bool {
    crate::gamecpp::global_objects::with_lobby_options(|options| options.fields_mut().mAllowCustomCivs)
}

/// Prices read the technology tables, which acquire the World themselves.
/// Take both pricing inputs together, then release the player before looking
/// up costs. The purchase also checks that the quoted inputs still match.
struct UpgradeBudget {
    available: u32,
    purchased: Vec<u32>,
}

impl UpgradeBudget {
    fn snapshot(player: u64) -> Option<Self> {
        with_player_civ(player, |_, civ| Self {
            available: civ.mAvailablePoints,
            purchased: civ.mPurchasedUpgrades.as_slice().to_vec(),
        })
    }

    fn quote(&self, upgrade: u32, allow: bool) -> (bool, u32) {
        let mut cost = 0;
        let affordable = ee_sim::tech::civilization::ee_tech_civ_can_afford(
            upgrade,
            &self.purchased,
            self.available,
            allow,
            Some(&mut cost),
        );
        (affordable, cost)
    }

    fn commit(&self, civ: &mut EeGameCivFields, upgrade: u32, cost: u32) -> bool {
        if civ.mAvailablePoints != self.available || civ.mPurchasedUpgrades.as_slice() != self.purchased {
            return false;
        }
        civ.mAvailablePoints = self.available.wrapping_sub(cost);
        civ.mPurchasedUpgrades.push(upgrade);
        true
    }
}

pub fn ee_gamecpp_civ_can_afford_all(player: u64, items: &[u32]) -> bool {
    let Some(budget) = UpgradeBudget::snapshot(player) else { return false };
    ee_sim::tech::civilization::ee_tech_civ_can_afford_all(&budget.purchased, items, budget.available, allow_custom())
}

/// The cost is needed even for a refused purchase.
pub(crate) fn price(player: u64, upgrade: u32) -> (bool, u32) {
    let Some(budget) = UpgradeBudget::snapshot(player) else { return (false, 0) };
    budget.quote(upgrade, allow_custom())
}

fn buy(player: u64, upgrade: u32, target: Option<i32>, purchase_rules: Option<bool>) -> bool {
    let owner = if let Some(allow) = purchase_rules {
        let Some(budget) = UpgradeBudget::snapshot(player) else { return false };
        let (affordable, cost) = budget.quote(upgrade, allow);
        if !affordable {
            return false;
        }
        with_player_civ_mut(player, |id, civ| budget.commit(civ, upgrade, cost).then_some(id)).flatten()
    } else {
        with_player_civ(player, |id, _| id)
    };
    let Some(id) = owner else { return false };
    apply(upgrade, target.unwrap_or(id as i32));
    with_player_civ_mut(player, |_, civ| civ.mUnchanged = false);
    true
}

pub(crate) fn buy_for_player(player: u64, upgrade: u32) {
    buy(player, upgrade, None, Some(allow_custom()));
}

/// The caller snapshots upgrades before this loop, including for staged players.
pub fn ee_gamecpp_civ_add_upgrades(player: u64, items: &[u32], target: i32, charge: bool) {
    for &upgrade in items {
        if !buy(player, upgrade, Some(target), charge.then(allow_custom)) {
            break;
        }
    }
}

pub fn ee_gamecpp_civ_apply_level21(player: u64) {
    let items = with_player_civ(player, |_, civ| civ.mPurchasedUpgrades.as_slice().to_vec()).unwrap_or_default();
    for u in items {
        if u & CIV_LEVEL_MASK == EE_TECH_CIV_DEFERRED_INDEX {
            apply(u, 0);
        }
    }
}

/// Reapply purchased upgrades after a load. Defer level 21 until every player exists.
pub fn ee_gamecpp_civ_reapply(player: u64) -> i32 {
    let Some((id, items)) = with_player_civ(player, |id, civ| (id as i32, civ.mPurchasedUpgrades.as_slice().to_vec()))
    else {
        return CIV_FAILED;
    };
    let (applied, deferred) = reapply(&items, |u| apply(u, id));
    with_player_civ_mut(player, |_, civ| {
        for u in deferred {
            civ.mDeferredUpgrades.push(u);
        }
    });
    if applied {
        0
    } else {
        CIV_FAILED
    }
}

pub fn ee_gamecpp_civ_apply_deferred(player: u64) -> i32 {
    let Some((id, deferred)) =
        with_player_civ(player, |id, civ| (id as i32, civ.mDeferredUpgrades.as_slice().to_vec()))
    else {
        return CIV_FAILED;
    };
    if !apply_all(&deferred, |u| apply(u, id)) {
        return CIV_FAILED;
    }
    with_player_civ_mut(player, |_, civ| civ.mDeferredUpgrades.clear());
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
pub fn ee_gamecpp_wonder_countdown(team: usize, out: &mut u32) -> *mut c_void {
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
    *out = value;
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
    fn technology_price_lookup_releases_the_player_before_reading_world_tables() {
        let mut staged = Box::new(ee_sim::world::player::Player::default());
        staged.civilization.mAvailablePoints = 50;
        staged.civilization.mUnchanged = true;
        let player = crate::sim_world::with_world_mut(|world| world.register_unplaced_player(staged));
        let budget = UpgradeBudget::snapshot(player).unwrap();
        // The fallback World enforces non-reentrant access, just like the game.
        assert_eq!(budget.quote(1, true), (true, 0));
        assert!(buy(player, 1, None, Some(true)));
        with_player_civ_mut(player, |_, civ| {
            assert_eq!(civ.mPurchasedUpgrades.as_slice(), &[1]);
            assert!(!civ.mUnchanged);
            assert!(!budget.commit(civ, 2, 7), "stale purchase list");
            assert_eq!(civ.mAvailablePoints, 50);
        })
        .unwrap();
        let budget = UpgradeBudget::snapshot(player).unwrap();
        let mut player = crate::sim_world::with_world_mut(|world| world.take_player_by_addr(player as usize)).unwrap();
        player.civilization.mAvailablePoints = 49;
        assert!(!budget.commit(&mut player.civilization, 2, 7), "stale balance");
        assert_eq!(player.civilization.mPurchasedUpgrades.as_slice(), &[1]);
    }

    #[test]
    fn player_and_editor_start_with_an_allocated_empty_civilization() {
        let mut civ = EeGameCivFields::default();
        civ.mDeferredUpgrades.push(12);
        civ.mAvailablePoints = 50;
        ee_gamecpp_civ_init(&mut civ);
        assert!(!civ.mName.is_null());
        assert!(civ.mName.bytes().is_empty());
        assert!(civ.mDeferredUpgrades.as_slice().is_empty());
        assert_eq!((civ.mMaxPoints, civ.mAvailablePoints), (0, 0));
        assert!(civ.mNoPointsAdded && civ.mUnchanged);
    }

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
