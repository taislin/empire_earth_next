//! The RTSUnit chain's calls without its vtable (units round 19, class families): `RTSUnit`, `EEUnit` and
//! `EEComplexUnit` had 30 virtuals (25 overridden), every caller a C++ member. Each is now a plain member of
//! `EEUnit` (ee/EEUnit.h; RTSUnit is folded into it) calling [`ee_units_unit_call`], which matches the object's kind
//! (`mObjectKind`, ee/EEUnitKind.h: 1 `EEUnit`, 2 `EEComplexUnit`) and runs the class's body, as the vtable chose
//! it. The destructors set the kind of their own class on entry (eu_more.rs `destroy`), so a call from a destructor
//! runs the destroyed class's body, as a virtual call there did.
//!
//! `EE_UNITS_VC_AS_UNIT` in `what` runs `EEUnit`'s body whatever the kind: the C++ hosts' `EEUnit::X()` base calls.
//! `GetModel`, `GetPosition` and `IsFoundation` read C++ members (the physical model, the player's class graphic) and
//! test the kind in C++ (EEComplexUnit.cpp); `Load`/`Save` pass the kind as `ee_units_unit_file`'s depth.

#![cfg(not(test))]

use std::os::raw::c_void;

use crate::game_ids::EEResourceType;
use crate::unit_ids::EEUnitCategory;
use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
use crate::units::rec;

/// `Invalidate()`
pub const EE_UNITS_VC_INVALIDATE: i32 = 1;
/// `CopyFrom(a)` (`a` the `RTSUnit*`)
pub const EE_UNITS_VC_COPY_FROM: i32 = 2;
/// `SightOnHere()`
pub const EE_UNITS_VC_SIGHT_ON_HERE: i32 = 3;
/// `SightOffHere()`
pub const EE_UNITS_VC_SIGHT_OFF_HERE: i32 = 4;
/// `Describe(*a)` (`a` the `UWideString*`)
pub const EE_UNITS_VC_DESCRIBE: i32 = 5;
/// `DescribeLong(*a)`
pub const EE_UNITS_VC_DESCRIBE_LONG: i32 = 6;
/// `RepairPointers(a, b)`
pub const EE_UNITS_VC_REPAIR_POINTERS: i32 = 7;
/// `Clear()`
pub const EE_UNITS_VC_CLEAR: i32 = 8;
/// `FreeNode()`
pub const EE_UNITS_VC_FREE_NODE: i32 = 9;
/// `LastDereference()`
pub const EE_UNITS_VC_LAST_DEREFERENCE: i32 = 10;
/// `SightOn(a, b)`
pub const EE_UNITS_VC_SIGHT_ON: i32 = 11;
/// `SightOff(a, b)`
pub const EE_UNITS_VC_SIGHT_OFF: i32 = 12;
/// `SightMoved(a, b, c, d)`
pub const EE_UNITS_VC_SIGHT_MOVED: i32 = 13;
/// `OutOfSynchDump(a, b)` (`a` the `FILE*`)
pub const EE_UNITS_VC_OUT_OF_SYNCH_DUMP: i32 = 14;
/// `IsPassableBy(a)` (`a` the `EEComplexUnit*`)
pub const EE_UNITS_VC_IS_PASSABLE_BY: i32 = 15;
/// `GetChecksum(a)`
pub const EE_UNITS_VC_GET_CHECKSUM: i32 = 16;
/// `FindAreaTile(a != 0, b)` (the tile packed: x low, y high)
pub const EE_UNITS_VC_FIND_AREA_TILE: i32 = 17;
/// `Kill(a & 1, a & 2, a & 4)`
pub const EE_UNITS_VC_KILL: i32 = 18;
/// `LoadMedia(a != 0)`
pub const EE_UNITS_VC_LOAD_MEDIA: i32 = 19;
/// `FinishLoad(a, b)`
pub const EE_UNITS_VC_FINISH_LOAD: i32 = 20;
/// with a call: `EEUnit`'s body whatever the object's kind (`EEUnit::X()`)
pub const EE_UNITS_VC_AS_UNIT: i32 = 0x100;

/// `EEUnit::IsPassableBy(other)`: a unit that doesn't block its tile, a dead one that is no resource, or wood for a
/// unit whose terrain mask has bit 14 (it crosses forests).
fn unit_is_passable_by(unit: u64, other: u64) -> bool {
    crate::units::uu_host::read(|t| {
        let Some(u) = rec::unit_view(t, unit) else { return false };
        let Some(c) = u.class() else { return false };
        let class = &c.unit_class().fields;
        !class.mBlocksTile
            || (u.hit_points() == 0 && class.mCategory != EEUnitCategory::kUnitCategoryResource as _)
            || (class.mResourceType == EEResourceType::kResourceWood as i32
                && rec::unit_view(t, other)
                    .and_then(|o| o.stats())
                    .is_some_and(|s| (s.upgrade().fields.mTerrainMask >> 14) & 1 != 0))
    })
}

/// `EEUnit::FinishLoad`: the loaded health fraction back to hit points (a unit with a class); 0.
fn unit_finish_load(unit: u64) -> i64 {
    let max_hp = crate::units::uu_host::read(|t| {
        rec::unit_view(t, unit).filter(|u| u.class().is_some()).and_then(|u| u.stats()).map(|s| s.max_hit_points())
    });
    if let Some(max_hp) = max_hp {
        rec::with_unit_mut(unit, |u| {
            crate::units::unit_load::finish_hit_points(&mut u.unit, max_hp as i32);
        });
    }
    0
}

pub mod game {
    use super::*;
    use std::ptr::null_mut;

    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_body::{EE_UNITS_CU_DO_INVALIDATE, EE_UNITS_CU_DO_KILL};
    use crate::units::cu_dump::game::{ee_units_cu_describe, ee_units_cu_out_of_synch_dump};
    use crate::units::cu_life::{EE_UNITS_CU_DO_COPY_FROM, EE_UNITS_CU_DO_FREE_NODE, EE_UNITS_CU_DO_GET_CHECKSUM};
    use crate::units::cu_misc::EE_UNITS_CU_DO_LOAD_MEDIA;
    use crate::units::cu_small::game::ee_units_cu_small;
    use crate::units::cu_small::{EE_UNITS_CU_S_DO_CLEAR, EE_UNITS_CU_S_DO_LAST_DEREFERENCE};
    use crate::units::cu_world::game::ee_units_cu_sight_moved;
    use crate::units::cu_world::{EE_UNITS_CU_DO_FIND_AREA_TILE, EE_UNITS_CU_DO_IS_PASSABLE_BY};
    use crate::units::dop_more::game::ee_units_dop_more;
    use crate::units::dop_more::EE_UNITS_DOPX_DO_FINISH_LOAD;
    use crate::units::dop_repair::game::ee_units_dop_repair_pointers;
    use crate::units::eu_body::game::ee_units_eu_body;
    use crate::units::eu_body::{EE_UNITS_EU_DO_FIND_AREA_TILE, EE_UNITS_EU_DO_KILL};
    use crate::units::eu_describe::game::ee_units_eu_describe;
    use crate::units::eu_more::game::ee_units_eu_more;
    use crate::units::eu_more::{
        EE_UNITS_EUM_DO_CLEAR, EE_UNITS_EUM_DO_COPY_FROM, EE_UNITS_EUM_DO_LAST_DEREFERENCE, EE_UNITS_EUM_DO_LOAD_MEDIA,
        EE_UNITS_EUM_DO_REMOVE,
    };
    use crate::units::sight_host::ee_units_sight;

    /// Safe handle-based entry point for Rust callers.
    pub(crate) fn call(stmt: i32, unit: u64, args: [i64; 4]) -> i64 {
        let [a, b, c, d] = args;
        let u = unit;
        let unit = std::ptr::with_exposed_provenance_mut(u as usize);
        let complex = stmt & EE_UNITS_VC_AS_UNIT == 0
            && rec::with_unit(u, |unit| unit.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT).unwrap_or(false);
        let call = stmt & !EE_UNITS_VC_AS_UNIT;
        let p = |v: i64| v as usize as *mut c_void;
        match (call, complex) {
            (EE_UNITS_VC_INVALIDATE, true) => {
                ee_units_cu_body(EE_UNITS_CU_DO_INVALIDATE, unit, 0, 0, 0);
            }
            (EE_UNITS_VC_INVALIDATE, false) => ee_units_eu_more(EE_UNITS_EUM_DO_REMOVE, unit, null_mut(), 0, 0),
            (EE_UNITS_VC_COPY_FROM, true) => {
                // EEUnitCast<EEComplexUnit>(a), a
                let other = if a != 0
                    && rec::with_unit(a as u64, |unit| unit.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT)
                        .unwrap_or(false)
                {
                    a
                } else {
                    0
                };
                ee_units_cu_body(EE_UNITS_CU_DO_COPY_FROM, unit, other, a, 0);
            }
            (EE_UNITS_VC_COPY_FROM, false) => ee_units_eu_more(EE_UNITS_EUM_DO_COPY_FROM, unit, p(a), 0, 0),
            (EE_UNITS_VC_SIGHT_ON_HERE | EE_UNITS_VC_SIGHT_OFF_HERE, true) => {
                let (tx, ty) =
                    rec::with_unit(u, |unit| (unit.rts.mTileX as u32, unit.rts.mTileY as u32)).unwrap_or((0, 0));
                ee_units_sight(u, tx, ty, u8::from(call == EE_UNITS_VC_SIGHT_ON_HERE));
            }
            (EE_UNITS_VC_DESCRIBE, true) => ee_units_cu_describe(unit, p(a)),
            (EE_UNITS_VC_DESCRIBE, false) => ee_units_eu_describe(unit, p(a), false),
            (EE_UNITS_VC_DESCRIBE_LONG, false) => ee_units_eu_describe(unit, p(a), true),
            (EE_UNITS_VC_REPAIR_POINTERS, true) => return ee_units_dop_repair_pointers(unit, a as u32, b as u32),
            (EE_UNITS_VC_CLEAR, true) => {
                ee_units_cu_small(EE_UNITS_CU_S_DO_CLEAR, unit, null_mut(), 0);
            }
            (EE_UNITS_VC_CLEAR, false) => ee_units_eu_more(EE_UNITS_EUM_DO_CLEAR, unit, null_mut(), 0, 0),
            (EE_UNITS_VC_FREE_NODE, true) => {
                ee_units_cu_body(EE_UNITS_CU_DO_FREE_NODE, unit, 0, 0, 0);
            }
            (EE_UNITS_VC_FREE_NODE, false) => crate::world::game_hooks::rts_free_node(u),
            (EE_UNITS_VC_LAST_DEREFERENCE, true) => {
                ee_units_cu_small(EE_UNITS_CU_S_DO_LAST_DEREFERENCE, unit, null_mut(), 0);
            }
            (EE_UNITS_VC_LAST_DEREFERENCE, false) => {
                ee_units_eu_more(EE_UNITS_EUM_DO_LAST_DEREFERENCE, unit, null_mut(), 0, 0)
            }
            (EE_UNITS_VC_SIGHT_ON | EE_UNITS_VC_SIGHT_OFF, true) => {
                ee_units_sight(u, a as u32, b as u32, u8::from(call == EE_UNITS_VC_SIGHT_ON))
            }
            (EE_UNITS_VC_SIGHT_MOVED, true) => ee_units_cu_sight_moved(unit, a, b, c, d),
            (EE_UNITS_VC_OUT_OF_SYNCH_DUMP, true) => ee_units_cu_out_of_synch_dump(unit, p(a)),
            (EE_UNITS_VC_IS_PASSABLE_BY, true) => {
                return ee_units_cu_body(EE_UNITS_CU_DO_IS_PASSABLE_BY, unit, a, 0, 0)
            }
            (EE_UNITS_VC_IS_PASSABLE_BY, false) => return i64::from(unit_is_passable_by(u, a as u64)),
            (EE_UNITS_VC_GET_CHECKSUM, true) => return ee_units_cu_body(EE_UNITS_CU_DO_GET_CHECKSUM, unit, a, 0, 0),
            (EE_UNITS_VC_FIND_AREA_TILE, true) => {
                return ee_units_cu_body(EE_UNITS_CU_DO_FIND_AREA_TILE, unit, a, b, 0)
            }
            (EE_UNITS_VC_FIND_AREA_TILE, false) => {
                return ee_units_eu_body(EE_UNITS_EU_DO_FIND_AREA_TILE, unit, a, b, 0)
            }
            (EE_UNITS_VC_KILL, true) => {
                ee_units_cu_body(EE_UNITS_CU_DO_KILL, unit, a, 0, 0);
            }
            (EE_UNITS_VC_KILL, false) => {
                ee_units_eu_body(EE_UNITS_EU_DO_KILL, unit, a, 0, 0);
            }
            (EE_UNITS_VC_LOAD_MEDIA, true) => {
                ee_units_cu_body(EE_UNITS_CU_DO_LOAD_MEDIA, unit, a, 0, 0);
            }
            (EE_UNITS_VC_LOAD_MEDIA, false) => ee_units_eu_more(EE_UNITS_EUM_DO_LOAD_MEDIA, unit, null_mut(), a, 0),
            (EE_UNITS_VC_FINISH_LOAD, true) => return ee_units_dop_more(EE_UNITS_DOPX_DO_FINISH_LOAD, unit, a, b),
            (EE_UNITS_VC_FINISH_LOAD, false) => return unit_finish_load(u),
            // EEUnit's empty bodies (SightOnHere, SightOffHere, SightOn, SightOff, SightMoved, OutOfSynchDump),
            // its 0 answers (RepairPointers, GetChecksum) and EEComplexUnit's empty DescribeLong
            _ => {}
        }
        0
    }
    /// The call `what` (`EE_UNITS_VC_*`, with `EE_UNITS_VC_AS_UNIT`: `EEUnit`'s body) on `unit` with the arguments
    /// `a`..`d`, by the unit's object kind; its answer (0 for a call without one).
    ///
    /// # Safety
    /// `unit` is a live `EEUnit` (or `EEComplexUnit`, its kind set); the arguments are what the call's C++ member
    /// takes.
    pub fn ee_units_unit_call(what: i32, unit: *mut c_void, a: i64, b: i64, c: i64, d: i64) -> i64 {
        call(what, unit as usize as u64, [a, b, c, d])
    }
}

/// The calls ee_game's RTS bodies make on a unit (rts units.rs and world.rs `cpp_shims!`: were C++ shims), by
/// address.
pub mod shims {
    use super::*;

    fn call(what: i32, unit: usize, a: i64, b: i64) {
        game::call(what, unit as u64, [a, b, 0, 0]);
    }

    /// `unit->SightOnHere()`
    pub fn sight_on_here(unit: usize) {
        call(EE_UNITS_VC_SIGHT_ON_HERE, unit, 0, 0)
    }

    /// `unit->SightOffHere()`
    pub fn sight_off_here(unit: usize) {
        call(EE_UNITS_VC_SIGHT_OFF_HERE, unit, 0, 0)
    }

    /// `unit->Invalidate()`
    pub fn invalidate(unit: usize) {
        call(EE_UNITS_VC_INVALIDATE, unit, 0, 0)
    }

    /// `unit->RepairPointers(first, second)`
    pub fn repair_pointers(unit: usize, first: u32, second: u32) {
        call(EE_UNITS_VC_REPAIR_POINTERS, unit, first as i64, second as i64)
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

    /// `EEUnitStoreLinked(unit)` (units round 21: was EEComplexUnit.cpp's `ee_rtsucpp_store_linked`)
    pub fn store_linked(unit: usize) {
        crate::units::us_fill::game::ee_units_store_linked(unit as u64)
    }

    /// `EEUnitStoreRemove(unit)` (units round 21: was EEComplexUnit.cpp's `ee_rtsucpp_store_remove`)
    pub fn store_remove(unit: usize) {
        crate::units::us_fill::game::ee_units_store_remove_object(unit as u64)
    }
}
