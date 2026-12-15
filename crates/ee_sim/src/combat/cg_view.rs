//! Combat world operations and model transforms.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::world::ShotClass;
use crate::combat::world_views::{inspect_or_global, read_class_for, read_player_for};
use crate::world::game_hooks::GameWorld;
use crate::world::view::UnitView;
use std::os::raw::c_void;

fn p(h: u64) -> *mut c_void {
    core::ptr::with_exposed_provenance_mut(h as usize)
}

pub(crate) fn cg_location_for(owner: Option<&dyn GameWorld>, unit: u64) -> [[f32; 4]; 4] {
    inspect_or_global(owner, |w| UnitView::from_world_handle(w, unit).map_or([[0.0; 4]; 4], |u| u.transform_in(w)))
}

/// `unit->SetTransformation(*m, true)` (its x and y are its last column).
pub(crate) fn cg_set_transformation(unit: u64, m: &ee_base::math::types::GeTransformation) {
    crate::units::u12a_small::game::set_transformation_of(unit, &m.m, true);
}

/// `EEQueryShotClass(class)`: what FireShot's class has (a projectile class, ammunition, a muzzle flash, a shot
/// effect).
pub(super) fn shot_class(owner: Option<&dyn GameWorld>, class: u64) -> ShotClass {
    read_class_for(owner, class, |k| ShotClass {
        projectile: k.links.mProjectileClass.is_some(),
        ammunition: k.fields.mUsesAmmunition,
        muzzle_flash: !k.links.mMuzzleFlashEffect.is_null(),
        shot_effect: !k.links.mShotEffect.is_null(),
    })
    .unwrap_or_default()
}

pub(super) fn take_hit(world_owner: Option<&dyn GameWorld>, victim: u64, source: u64, amount: i32) {
    let owner = crate::units::cu_fwd_view::owner(source);
    let id = read_player_for(world_owner, owner, |pl| pl.rts.mPlayerID as u32).unwrap_or(0);
    crate::units::eu_hit::game::ee_units_eu_take_hit(p(victim), p(source), i64::from(amount), id, 1);
}
