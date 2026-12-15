//! A player's kind (player/tech round 9: EEPlayer's family without a vtable). The original's EEHumanPlayer and
//! EEComputerPlayer overrode 25 of EEPlayer's virtuals; the kind is now a tag in the player's first record
//! ([`EeUnitsPlayerKind`], where the vtable pointer was, so no other record moved) and each overridden call is a match
//! on it here: a computer player's body (ee_sim cp player_game.rs, which calls the player's own body below directly),
//! else the player's own (EEPlayer's: Rust over the player's records, or nothing where the original's was empty).
//! The C++ callers call these exports directly.

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
#![cfg_attr(test, allow(dead_code, unused_variables, unused_imports))] // the bodies are the game's (not(test))

#[cfg(not(test))]
use crate::units::player_native::PlayerMutation;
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

/// `EEPlayer::AddResource`: the resource raised, the game log's income.
pub fn own_add_resource(p: u64, index: i32, amount: i32) {
    crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(p), |pl| {
        let caps = &mut pl.saved.mResourceCaps;
        caps[index as usize] = caps[index as usize].wrapping_add(amount);
        pl.ai_session().shared.log.income(pl, index, amount);
    });
}

/// `EEPlayer::TakeResource`.
pub fn own_take_resource(p: u64, index: i32, amount: i32) {
    crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(p), |pl| {
        let caps = &mut pl.saved.mResourceCaps;
        caps[index as usize] = caps[index as usize].wrapping_sub(amount);
    });
}

/// `EEPlayer::CanProduce`.
pub fn own_can_produce(
    p: u64,
    tech: i32,
    class: i32,
    count: i32,
    check: bool,
    wonder: i32,
    reason: Option<&mut ee_base::ustring::EeUWideStringObj>,
) -> bool {
    #[cfg(not(test))]
    return crate::units::player::refs_of(p)
        .is_some_and(|refs| refs.economy(|e| e.can_produce((tech, class, count), check, wonder, reason)));
    #[cfg(test)]
    false
}

/// `EEPlayer::Pay`.
pub fn own_pay(p: u64, tech: u64, unit_type: i32, fraction: f32) {
    #[cfg(not(test))]
    if let Some(refs) = crate::units::player::refs_of(p) {
        refs.economy(|e| e.pay(tech, unit_type, fraction));
    }
}

/// `EEPlayer::PayImprovement`.
pub fn own_pay_improvement(p: u64, class: u64, improvement: i32) {
    #[cfg(not(test))]
    if let Some(refs) = crate::units::player::refs_of(p) {
        refs.economy(|e| e.pay_improvement(class, improvement));
    }
}

/// Base bookkeeping also used by computer players before their AI notifications.
#[cfg(not(test))]
pub(crate) fn own_unit_placed(player: u64, unit: u64) {
    if let Some(refs) = super::player::refs_of(player) {
        super::player::with_ref(&refs, |p| p.unit_placed(unit));
    }
}
#[cfg(not(test))]
pub(crate) fn own_unit_taken(player: u64, unit: u64, swapped: bool) {
    if let Some(refs) = super::player::refs_of(player) {
        super::player::with_ref(&refs, |p| p.unit_taken(unit, swapped));
    }
}
#[cfg(not(test))]
pub(crate) fn own_unit_completed(player: u64, unit: u64) {
    if let Some(refs) = super::player::refs_of(player) {
        super::player::with_ref(&refs, |p| p.unit_completed(unit));
    }
}

/// `EEPlayer::DamageTaken`.
pub fn own_damage_taken(p: u64, attacker: i32, amount: i32) {
    #[cfg(not(test))]
    crate::units::player_body::damage_taken(
        &mut crate::units::group_host::GameGroups,
        p,
        attacker as i64,
        amount as i64,
    );
}

/// `EEPlayer::Clear`.
pub fn own_clear(p: u64) {
    #[cfg(not(test))]
    crate::units::player_body::clear(&mut crate::units::group_host::GameGroups, p);
}

/// `EEPlayer::UnitsSwapped`: replace handles in physics order.
pub fn own_units_swapped(p: u64, swaps: &[(u64, u64)]) {
    #[cfg(not(test))]
    {
        crate::units::player_body::game::ee_units_player_units_swapped(p, swaps);
    }
    #[cfg(test)]
    let _ = (p, swaps);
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
    super::player_native::PlayerEdit::Detach { player, unit }.apply();
}

pub(super) fn detach_in(world: &mut crate::World, player: u64, unit: u64) {
    let computer = world.player_by_handle(player).is_some_and(|p| p.kind.mKind == EeUnitsPlayerKindTag::Computer);
    let Some(unit) = super::rec::unit_mut_in(world, unit) else { return };
    if computer {
        if unit.rts.mObjectKind.mValue == super::kinds::EE_OBJECT_COMPLEX_UNIT {
            crate::cp::player_ops::detach_unit(&mut unit.complex);
        }
    } else {
        unit.complex.mIsDetachedFromAI = true;
    }
}

#[test]
fn only_computer_owned_complex_units_enter_the_detached_state() {
    let mut w = crate::World::new();
    for (kind, complex, detached, expected) in [
        (EeUnitsPlayerKindTag::Human, true, true, 45),
        (EeUnitsPlayerKindTag::Computer, false, false, 45),
        (EeUnitsPlayerKindTag::Computer, true, true, 290008),
    ] {
        let mut p = Box::new(crate::world::Player::new());
        p.kind.mKind = kind;
        let player = w.register_unplaced_player(p);
        let mut unit = Box::new(crate::world::unit::Unit::new(complex));
        unit.rts.mObjectKind.mValue = if complex { super::kinds::EE_OBJECT_COMPLEX_UNIT } else { 0 };
        unit.complex.mAIState = 45;
        let (id, handle) = w.units_mut().insert(unit, false);
        detach_in(&mut w, player, handle);
        let c = &w.units().get(id).unwrap().complex;
        assert_eq!((c.mIsDetachedFromAI, c.mAIState), (detached, expected));
    }
}

/// Safe internal `CanProduce` dispatch on `player`.
#[cfg(not(test))]
pub fn can_produce(
    p: u64,
    tech_cls_cnt: (i32, i32, i32),
    check_cost: bool,
    wonder_mode: i32,
    reason: Option<&mut ee_base::ustring::EeUWideStringObj>,
) -> bool {
    let (tech, class, count) = tech_cls_cnt;
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => {
            cp::ee_cp_pl_can_produce(p, tech, class, count, check_cost, wonder_mode, reason)
        }
        _ => own_can_produce(p, tech, class, count, check_cost, wonder_mode, reason),
    }
}

/// `UnitPlaced(unit)`.
#[cfg(not(test))]
pub fn unit_placed(p: u64, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_placed(p, unit),
        _ => own_unit_placed(p, unit),
    }
}

/// `UnitTaken(unit, swapped)`.
#[cfg(not(test))]
pub fn unit_taken(p: u64, unit: u64, swapped: bool) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_taken(p, unit, swapped),
        _ => own_unit_taken(p, unit, swapped),
    }
}

/// `UnitCompleted(unit)`.
#[cfg(not(test))]
pub fn unit_completed(p: u64, unit: u64) {
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_unit_completed(p, unit),
        _ => own_unit_completed(p, unit),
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
pub(crate) fn unit_stranded(player: u64, unit: u64) {
    if is_computer(player) {
        cp::ee_cp_pl_unit_stranded(player, unit);
    }
}

/// Convert the physics pairs once. AI, player, goal and air traffic updates
/// all borrow the same ordered list, including pairs with a null handle.
#[cfg(not(test))]
pub fn ee_units_player_units_swapped_kind(player: *mut c_void, swaps: &[[usize; 2]]) {
    let p = player as u64;
    let pairs: Vec<_> = swaps.iter().map(|&[old, new]| (old as u64, new as u64)).collect();
    match kind_of(p) {
        EeUnitsPlayerKindTag::Computer => cp::ee_cp_pl_units_swapped(p, &pairs),
        _ => own_units_swapped(p, &pairs),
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
        crate::units::player_rest::refresh_town_groups(&mut crate::units::player_rest::game::Game, player as u64);
    }
}

/// `UnitGoalDone(unit)`.
#[cfg(not(test))]
pub fn unit_goal_done(p: u64, unit: u64) {
    use super::player_rest::{self, GoalFinish};
    if let GoalFinish::Computer = player_rest::unit_goal_done(&mut player_rest::game::Game, p, unit) {
        cp::ee_cp_pl_unit_goal_done(p, unit);
    }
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
