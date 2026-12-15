//! Native unit AI operations shared with typed action and update handlers.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use ee_base::math::types::GeTransformation;
use std::ffi::c_void;

pub(crate) fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// `mUnitClass`
pub(crate) fn class_of(unit: u64) -> u64 {
    crate::units::rec::unit_class_handle(unit)
}

/// `class->ActionChanged(unit)` (its inline body's one call)
pub(crate) fn action_changed(class: u64, unit: u64) {
    crate::units::uck_kinds::game::action_changed(class, unit);
}

/// `unit->StartAction(action)`
pub(crate) fn start_action(unit: u64, action: i64) {
    crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), unit, action as i32 as i64);
}

/// `unit->FindPassenger(id)`
pub(crate) fn find_passenger(unit: u64, id: u32) -> u64 {
    crate::units::cu_world::find_passenger(&mut crate::units::cu_body::game::Game::default(), unit, i64::from(id))
}

/// `unit->DistanceSquared3D(point)`
pub(super) fn distance_3d(unit: u64, point: [f32; 3]) -> f32 {
    crate::units::uc_rest::game::distance_3d(unit, point)
}

/// `player->NoticeForeignUnit(unit)`: a player meets another when it first sees a unit of a non-gaia player.
pub(crate) fn notice_foreign(player: u64, unit: u64) {
    let owner = crate::units::cu_fwd_view::owner(unit);
    let non_gaia = crate::units::rec::with_player(owner, |p| p.id() != 0).unwrap_or(false);
    if non_gaia {
        crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(player), |p| {
            if p.saved.mCombatState == 0 {
                p.saved.mCombatState = 1;
            }
        });
    }
}

/// `EEUGRust::NewAttackUnit(attacker, target, arg, false)`
pub(crate) fn new_attack(attacker: u64, target: u64, arg: bool) -> usize {
    crate::units::goal_calls::attack(arg, attacker, target, false) as usize
}

/// The internal transform and bounding box come from one model frame.
pub(super) fn sunk_top_z(unit: u64) -> f32 {
    let (assets, source) = crate::units::player_units::UnitQuery::Unit(unit)
        .read(|world, handle| {
            let source = crate::units::rec::unit_in(world, handle).map(|u| {
                let pm = &u.physical_model;
                (super::uu_cases::unit_position_in(world, u), pm.model, pm.frame, pm.location.m, pm.scale)
            });
            (world.shared.clone(), source)
        })
        .expect("model query on a registered game");
    let (position, model, frame, m, scale) = source.unwrap_or(([0.; 3], None, 0, [[0.; 4]; 4], 1.));
    let snapshot = assets.models.frame(model, frame);
    let transform =
        crate::units::cls_condition::sunk_transform(position, GeTransformation { m }, snapshot.internal, scale);
    snapshot.bounds.transform(&transform).top_right_back.z
}
