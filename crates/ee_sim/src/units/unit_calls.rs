//! Direct calls on the RTSUnit hierarchy. The live kind is checked at each
//! virtual boundary because destruction changes it before calling base methods.

#![cfg(not(test))]

use crate::game_ids::EEResourceType;
use crate::unit_ids::EEUnitCategory;
use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
use crate::units::rec;

/// `EEUnit::IsPassableBy(other)`: a unit that doesn't block its tile, a dead one that is no resource, or wood for a
/// unit whose terrain mask has bit 14 (it crosses forests).
fn unit_is_passable_by(
    world: &crate::World,
    unit: &crate::world::Unit,
    class: Option<&crate::world::UnitClass>,
    other: u64,
) -> bool {
    if unit.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT {
        return super::cu_world::is_passable_by(world, unit, class, other);
    }
    let Some(class) = class else { return false };
    let class = &class.fields;
    !class.mBlocksTile
        || (unit.unit.mHitPoints == 0 && class.mCategory != EEUnitCategory::kUnitCategoryResource as _)
        || (class.mResourceType == EEResourceType::kResourceWood as i32
            && crate::world::UnitView::from_world_handle(world, other)
                .and_then(|o| o.stats())
                .is_some_and(|s| (s.upgrade().fields.mTerrainMask >> 14) & 1 != 0))
}

pub mod game {
    use super::*;
    use crate::units::{
        cu_body, cu_body::game::Game as Complex, cu_life, cu_misc, cu_small, cu_world, dop_more, dop_repair, eu_more,
    };

    fn complex(unit: u64) -> bool {
        rec::with_unit(unit, |u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT).unwrap_or(false)
    }

    /// Copying a transport can recursively convert its passengers. Resolve
    /// object kinds first, then compare the players only at the transfer step.
    pub(crate) fn copy_from(unit: u64, source: u64, transfer: impl FnOnce(u64, cu_life::PassengerTransfer)) {
        if !cu_life::copy_from(&mut Complex::default(), unit, source, |_, other, owners| transfer(other, owners)) {
            eu_more::copy_from(&mut eu_more::game::Game, unit, source);
        }
    }

    pub fn invalidate(unit: u64) {
        if complex(unit) {
            cu_body::invalidate(&mut Complex::default(), unit)
        } else {
            eu_more::remove(&mut eu_more::game::Game, unit, false)
        }
    }
    pub fn sight_here(unit: u64, on: bool) {
        if let Some((true, x, y)) =
            rec::with_unit(unit, |u| (u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT, u.rts.mTileX, u.rts.mTileY))
        {
            crate::units::sight_host::ee_units_sight(unit, x as u32, y as u32, u8::from(on));
        }
    }
    pub fn repair_pointers(unit: u64, major: u32, minor: u32) {
        if complex(unit) {
            dop_repair::game::repair_pointers(unit, major, minor);
        }
    }
    pub fn clear(unit: u64) {
        if complex(unit) {
            cu_small::clear(&mut Complex::default(), unit)
        } else {
            eu_more::clear(&mut eu_more::game::Game, unit)
        }
    }
    pub(crate) fn free_node(unit: u64) {
        if complex(unit) {
            cu_life::free_node(&mut Complex::default(), unit)
        } else {
            crate::units::eu_more::rts_free_node(&mut crate::units::eu_more::Game, unit)
        }
    }
    pub(crate) fn is_passable_by(unit: u64, other: u64) -> bool {
        rec::with_unit_and_class(unit, |world, unit, class| unit_is_passable_by(world, unit, class, other))
            .unwrap_or(false)
    }
    pub fn checksum(unit: u64, flags: u32) -> i64 {
        if complex(unit) {
            cu_life::get_checksum(&mut Complex::default(), unit, flags)
        } else {
            0
        }
    }
    pub(crate) fn area_tile(unit: u64, land: bool, range: i64) -> (i64, i64) {
        if complex(unit) {
            cu_world::find_area_tile(&mut Complex::default(), unit, land, range)
        } else {
            crate::units::eu_body::game::area_tile(unit, land, range)
        }
    }
    pub fn kill(unit: u64, killed: bool, keep_research: bool, other: bool) {
        if complex(unit) {
            cu_body::kill(&mut Complex::default(), unit, killed, keep_research, other)
        } else {
            crate::units::eu_body::game::kill(unit, killed, keep_research, other)
        }
    }
    pub fn load_media(unit: u64, foundation: bool) {
        if complex(unit) {
            cu_misc::load_media(&mut Complex::default(), unit, foundation)
        } else {
            eu_more::load_media(&mut eu_more::game::Game, unit, foundation)
        }
    }
    pub(crate) fn finish_load(unit: u64, major: i32, minor: i32) {
        if complex(unit) {
            dop_more::game::finish_load(unit, major as u32, minor as u32);
        }
        crate::units::step::UnitStep::live(unit, |step| step.finish_load());
    }
}

/// The calls ee_game's RTS bodies make on a unit (rts units.rs and world.rs `cpp_shims!`: were C++ shims), by
/// address.
pub mod shims {
    use super::*;

    /// `unit->SightOnHere()`
    pub fn sight_on_here(unit: usize) {
        game::sight_here(unit as u64, true)
    }

    /// `unit->SightOffHere()`
    pub fn sight_off_here(unit: usize) {
        game::sight_here(unit as u64, false)
    }

    /// `unit->Invalidate()`
    pub fn invalidate(unit: usize) {
        game::invalidate(unit as u64)
    }

    /// `unit->RepairPointers(first, second)`
    pub fn repair_pointers(unit: usize, first: u32, second: u32) {
        game::repair_pointers(unit as u64, first, second)
    }

    fn ref_op(unit: usize, add: bool) {
        if add {
            crate::units::cu_fwd_view::add_unit_ref(unit as u64);
        } else {
            crate::units::cu_fwd_view::release_unit_ref(unit as u64);
        }
    }

    /// `unit->Reference()`
    pub fn reference(unit: usize) {
        ref_op(unit, true)
    }

    /// `unit->Dereference()`
    pub fn dereference(unit: usize) {
        ref_op(unit, false)
    }
}
