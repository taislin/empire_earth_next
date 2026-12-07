//! A player's kind (player/tech round 9: EEPlayer's family without a vtable). The original's EEHumanPlayer and
//! EEComputerPlayer overrode 25 of EEPlayer's virtuals; the kind is now a tag in the player's first record
//! ([`EeUnitsPlayerKind`], where the vtable pointer was, so no other record moved) and each overridden call is a match
//! on it here: a computer player's body (ee_sim cp player_game.rs, which calls the player's own body below directly),
//! else the player's own (EEPlayer's: Rust over the player's records, or nothing where the original's was empty).
//! The C++ callers call these exports directly.

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
#![cfg_attr(test, allow(dead_code, unused_variables, unused_imports))] // the bodies are the game's (not(test))

use std::ffi::c_void;

#[cfg(not(test))]
use crate::cp::player_game as cp;

/// What kind of player an `EEPlayer` is (`EeUnitsPlayerKind::mKind`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EeUnitsPlayerKindTag {
    /// constructing or destroying (the original's EEPlayer vtable: every override inactive)
    #[default]
    Plain = 0,
    /// a human player (was EEHumanPlayer)
    Human = 1,
    /// a computer player (an EEComputerPlayer)
    Computer = 2,
}

/// A player's kind tag (`Plain`, `Human`, or `Computer`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeUnitsPlayerKind {
    pub mKind: EeUnitsPlayerKindTag,
}

/// Player `p`'s kind (`Plain` for none).
pub fn kind_of(p: u64) -> EeUnitsPlayerKindTag {
    crate::units::player::with_player(p, |pl| pl.kind.mKind).unwrap_or(EeUnitsPlayerKindTag::Plain)
}

/// Whether player `p` is a computer player.
pub fn is_computer(p: u64) -> bool {
    kind_of(p) == EeUnitsPlayerKindTag::Computer
}

// ---------------------------------------------------------------------------------------------------------------
// The player's own bodies (EEPlayer's), which a computer player's bodies call too

#[cfg(not(test))]
#[allow(clippy::too_many_arguments)] // ee_units_player_econ's own arguments
fn econ(p: u64, kind: u32, object: u64, a: i64, b: i64, c: i64, d: i64, e: i64, f: f32, text: u64) -> i64 {
    match crate::units::player::refs_of(p) {
        Some(r) => crate::units::player_econ::game::run_econ(
            &r,
            kind,
            &crate::units::player_econ::EconArgs { object, a, b, c, d, e, f, text },
        ),
        None => 0,
    }
}

/// `EEPlayer::AddResource`: the resource raised, the game log's income.
pub fn own_add_resource(p: u64, index: i32, amount: i32) {
    crate::units::rec::with_player_mut(p, |pl| {
        let caps = &mut pl.saved.mResourceCaps;
        caps[index as usize] = caps[index as usize].wrapping_add(amount);
    });
    #[cfg(not(test))]
    (crate::host::game().ee_game_log_income)(p, index, amount);
}

/// `EEPlayer::TakeResource`.
pub fn own_take_resource(p: u64, index: i32, amount: i32) {
    crate::units::rec::with_player_mut(p, |pl| {
        let caps = &mut pl.saved.mResourceCaps;
        caps[index as usize] = caps[index as usize].wrapping_sub(amount);
    });
}

/// `EEPlayer::CanProduce`.
pub fn own_can_produce(p: u64, tech: i32, class: i32, count: i32, check: bool, wonder: i32, reason: u64) -> bool {
    #[cfg(not(test))]
    return econ(
        p,
        crate::units::player_econ::EE_UNITS_ECON_CAN_PRODUCE,
        0,
        tech as i64,
        class as i64,
        count as i64,
        check as i64,
        wonder as i64,
        0.0,
        reason,
    ) != 0;
    #[cfg(test)]
    false
}

/// `EEPlayer::Pay`.
pub fn own_pay(p: u64, tech: u64, unit_type: i32, fraction: f32) {
    #[cfg(not(test))]
    econ(p, crate::units::player_econ::EE_UNITS_ECON_PAY, tech, unit_type as i64, 0, 0, 0, 0, fraction, 0);
}

/// `EEPlayer::PayImprovement`.
pub fn own_pay_improvement(p: u64, class: u64, improvement: i32) {
    #[cfg(not(test))]
    econ(p, crate::units::player_econ::EE_UNITS_ECON_PAY_IMPROVEMENT, class, improvement as i64, 0, 0, 0, 0, 0.0, 0);
}

/// `EEPlayer::UnitPlaced` (1), `UnitTaken` (2, `flag`: swapped), `UnitCompleted` (3): the unit bookkeeping.
pub fn own_unit(p: u64, what: u32, unit: u64, flag: bool) {
    #[cfg(not(test))]
    if let Some(r) = crate::units::player::refs_of(p) {
        crate::units::player_units::run_units(&r, what, unit, (flag, false));
    }
}

/// `EEPlayer::DamageTaken`.
pub fn own_damage_taken(p: u64, attacker: i32, amount: i32) {
    #[cfg(not(test))]
    crate::units::player_body::game::run_body(
        p,
        crate::units::player_body::EE_UNITS_PLAYER_DO_DAMAGE,
        (0, attacker as i64, amount as i64),
        0.0,
    );
}

/// `EEPlayer::Clear`.
pub fn own_clear(p: u64) {
    #[cfg(not(test))]
    crate::units::player_body::game::run_body(p, crate::units::player_body::EE_UNITS_PLAYER_DO_CLEAR, (0, 0, 0), 0.0);
}

/// `EEPlayer::RepairPointers`.
pub fn own_repair_pointers(p: u64, major: u32, minor: u32) -> i32 {
    #[cfg(not(test))]
    return crate::units::player_body::game::run_body(
        p,
        crate::units::player_body::EE_UNITS_PLAYER_DO_REPAIR_POINTERS,
        (major as u64, minor as i64, 0),
        0.0,
    ) as i32;
    #[cfg(test)]
    0
}

/// `EEPlayer::UnitsSwapped`: (old, new) pairs, the data of `vector` (a `std::vector<EEPUnitSwap>`).
pub fn own_units_swapped(p: u64, swaps: &[[usize; 2]], vector: u64) {
    #[cfg(not(test))]
    {
        let pairs: Vec<[*mut c_void; 2]> = swaps
            .iter()
            .map(|&[old, new]| [std::ptr::with_exposed_provenance_mut(old), std::ptr::with_exposed_provenance_mut(new)])
            .collect();
        crate::units::player_body::game::ee_units_player_units_swapped(
            p as usize as *mut c_void,
            &pairs,
            vector as usize as *mut c_void,
        );
    }
    #[cfg(test)]
    let _ = (p, swaps, vector);
}

// ---------------------------------------------------------------------------------------------------------------
// The overridden calls: a match on the kind

/// `AddResource(index, amount)`.
///
/// # Safety
/// `player` is a live player.
#[cfg(not(test))]
pub fn ee_units_player_add_resource(player: *mut c_void, index: i32, amount: i32) {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_add_resource(p, index, amount),
        _ => own_add_resource(p, index, amount),
    }
}

/// `TakeResource(index, amount)`.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_take_resource(player: *mut c_void, index: i32, amount: i32) {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_take_resource(p, index, amount),
        _ => own_take_resource(p, index, amount),
    }
}

/// `DetachUnitFromAI(unit)`: the unit marked detached (a computer player's also sets its AI state).
#[cfg(not(test))]
pub fn detach_unit(player: u64, unit: u64) {
    match kind_of(player) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_detach_unit(unit),
        _ => {
            crate::units::rec::with_unit_mut(unit, |u| {
                if !u.complex.mIsDetachedFromAI {
                    u.complex.mIsDetachedFromAI = true;
                }
            });
        }
    }
}

/// Safe internal `CanProduce` dispatch on `player`.
#[cfg(not(test))]
pub(crate) fn can_produce(
    p: u64,
    tech_cls_cnt: (i32, i32, i32),
    check_cost: bool,
    wonder_mode: i32,
    reason: u64,
) -> bool {
    let (tech, class, count) = tech_cls_cnt;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => {
            cp::ee_cp_pl_can_produce(p, tech, class, count, check_cost, wonder_mode, reason)
        }
        _ => own_can_produce(p, tech, class, count, check_cost, wonder_mode, reason),
    }
}

/// `CanProduce(technology, unit class, count, check the cost, wonder mode, reason)` (`reason`: null or a
/// `UWideString`).
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_can_produce(
    player: *mut c_void,
    tech: i32,
    class: i32,
    count: i32,
    check_cost: bool,
    wonder_mode: i32,
    reason: *mut c_void,
) -> bool {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => {
            cp::ee_cp_pl_can_produce(p, tech, class, count, check_cost, wonder_mode, reason as u64)
        }
        _ => own_can_produce(p, tech, class, count, check_cost, wonder_mode, reason as u64),
    }
}

/// `UnitPlaced(unit)`.
#[cfg(not(test))]
pub fn unit_placed(p: u64, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_placed(p, unit),
        _ => own_unit(p, 1, unit, false),
    }
}

/// `UnitTaken(unit, swapped)`.
#[cfg(not(test))]
pub fn unit_taken(p: u64, unit: u64, swapped: bool) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_taken(p, unit, swapped),
        _ => own_unit(p, 2, unit, swapped),
    }
}

/// `UnitCompleted(unit)`.
#[cfg(not(test))]
pub fn unit_completed(p: u64, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_completed(p, unit),
        _ => own_unit(p, 3, unit, false),
    }
}

/// `DamageTaken(attacker, amount, unit)`.
#[cfg(not(test))]
pub fn damage_taken(p: u64, attacker: i32, amount: i32, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_damage_taken(p, attacker, amount, unit),
        _ => own_damage_taken(p, attacker, amount),
    }
}

/// `EpochMediaLoaded(epoch)` (`loaded`) and `EpochMediaUnloaded(epoch)`: a computer player's only.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_epoch_media(player: *mut c_void, epoch: i32, loaded: bool) {
    let p = player as u64;
    if is_computer(p) {
        cp::ee_cp_pl_epoch_media(p, epoch, loaded);
    }
}

/// `EpochReached(epoch)`: a computer player's only.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_epoch_reached(player: *mut c_void, epoch: i32) {
    let p = player as u64;
    if is_computer(p) {
        cp::ee_cp_pl_epoch_reached(p, epoch);
    }
}

/// `FlareReceived(from, tile)`: a computer player's only.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_flare_received(player: *mut c_void, from: *mut c_void, x: i32, y: i32) {
    let p = player as u64;
    if is_computer(p) {
        cp::ee_cp_pl_flare(p, from as u64, x, y);
    }
}

/// `UnitStranded(unit)`: a computer player's only.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_unit_stranded(player: *mut c_void, unit: *mut c_void) {
    let p = player as u64;
    if is_computer(p) {
        cp::ee_cp_pl_unit_stranded(p, unit as u64);
    }
}

/// `UnitsSwapped(swaps)`: (old, new) pairs (`EEPUnitSwap`s), the data of `vector` (a `std::vector<EEPUnitSwap>`).
#[cfg(not(test))]
pub fn ee_units_player_units_swapped_kind(player: *mut c_void, swaps: &[[usize; 2]], vector: *mut c_void) {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => {
            let pairs: Vec<cp::EeCpUnitSwap> =
                swaps.iter().map(|&[old, new]| cp::EeCpUnitSwap { old: old as u64, new: new as u64 }).collect();
            cp::ee_cp_pl_units_swapped(p, &pairs, vector as u64)
        }
        _ => own_units_swapped(p, swaps, vector as u64),
    }
}

/// `PayImprovement(class, improvement)`.
#[cfg(not(test))]
pub fn pay_improvement(p: u64, class: u64, improvement: i32) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_pay_improvement(p, class, improvement),
        _ => own_pay_improvement(p, class, improvement),
    }
}

/// `Pay(technology, unit type, fraction)`.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_pay(player: *mut c_void, tech: *mut c_void, unit_type: i32, fraction: f32) {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_pay(p, tech as u64, unit_type, fraction),
        _ => own_pay(p, tech as u64, unit_type, fraction),
    }
}

/// `RefreshTownGroups()`: a computer player's does nothing.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_refresh_town_groups(player: *mut c_void) {
    if !is_computer(player as u64) {
        crate::units::player_rest::game::run_rest(
            player as u64,
            crate::units::player_rest::EE_UNITS_PLAYER_REST_REFRESH_TOWN_GROUPS,
            (0, 0, 0),
        );
    }
}

/// `UnitGoalDone(unit)`.
#[cfg(not(test))]
pub fn unit_goal_done(p: u64, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_goal_done(p, unit),
        _ => {
            crate::units::player_rest::game::run_rest(
                p,
                crate::units::player_rest::EE_UNITS_PLAYER_REST_UNIT_GOAL_DONE,
                (unit, 0, 0),
            );
        }
    }
}

/// `AvoidsEnemies(unit)`: a computer player's only (else false).
#[cfg(not(test))]
pub fn avoids_enemies(p: u64, unit: u64) -> bool {
    is_computer(p) && cp::ee_cp_pl_avoids_enemies(p, unit)
}

/// `Clear()`.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_clear(player: *mut c_void) {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_clear(p),
        _ => own_clear(p),
    }
}

/// `RepairPointers(major, minor)`.
///
/// # Safety
/// As [`ee_units_player_add_resource`].
#[cfg(not(test))]
pub fn ee_units_player_repair_pointers(player: *mut c_void, major: u32, minor: u32) -> i32 {
    let p = player as u64;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_repair_pointers(p, major, minor),
        _ => own_repair_pointers(p, major, minor),
    }
}
