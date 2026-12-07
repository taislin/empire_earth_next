//! The compound operations of the Rust contagion manager's and the calamity record's C++ hosts (game core lane,
//! round 9; were cases of EEContagionManager.cpp's `ee_contagion_world` and EECalamity.cpp's `EECalamityIoCall`): a
//! unit's reference, its calamity flags, the units near a unit, a unit's immunity, a calamity's index, the saved class
//! and tile. The units' references, the collector, the class lookup and the file I/O are Rust's (game core 26: were
//! EEContagionManager.cpp's `EECore9OpB5` cases); the host cases call these (`ee_gamecpp_contagion_*`, `ee_gamecpp_calamity_io_*`).
//!
//! Simulation code (RUST_PLAN 2.1): the near area's floors are `UMFloor`'s.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_base::math::um;

use super::persistent::Pf;
use super::{ptr, P};

/// `kContagionNew` (static_assert'd in EEContagionManager.cpp).
const CG_CONTAGION_NEW: i64 = 4;

/// EE_CONTAGION_WORLD_REFERENCE: the unit referenced (`add`) or dereferenced.
pub fn ee_gamecpp_contagion_reference(unit: u64, add: u64) -> i64 {
    if add != 0 {
        super::unit_reference(unit as P);
    } else {
        super::unit_dereference(unit as P);
    }
    0
}

/// EE_CONTAGION_WORLD_MARK: the calamity's class flags set on (`set`) or cleared from the unit's complex unit.
pub fn ee_gamecpp_contagion_mark(unit: u64, calamity: u64, set: u64) -> i64 {
    let cx = crate::gamecpp::records::complex_of(unit as P);
    let class = crate::gamecpp::records::cal_links(calamity as P).mClass as P;
    // SAFETY: the calamity's live class's record (`mClass->mClassFlags`)
    let flags = unsafe { (*crate::gamecpp::records::kl_fields(class)).mClassFlags };
    if cx != 0 {
        // SAFETY: the complex unit's record
        let f = unsafe { &mut (*crate::gamecpp::records::cx_fields(cx)).mCalamityFlags };
        *f = if set != 0 { *f | flags } else { *f & !flags };
    }
    0
}

/// The tile area a radius around a point covers (`U2DRectangle<long>`: bottom, left, right, top).
fn near_area(at: Ge3DPoint, radius: f32) -> [i32; 4] {
    let left = um::floor(at.x - radius) as i32;
    let top = um::floor(at.y - radius) as i32;
    let right = um::floor(at.x + radius) as i32;
    let bottom = um::floor(at.y + radius) as i32;
    [bottom, left, right, top]
}

/// EE_CONTAGION_WORLD_NEAR (GetUnitsInArea): the units in the square of the radius around the unit, unless it is
/// inside a carrier.
pub fn ee_gamecpp_contagion_near(unit: u64, radius: f32, out: &mut Vec<u64>) -> i64 {
    let cx = unit as P;
    let mut at = Ge3DPoint::default();
    crate::gamecpp::gameops_direct::un_position(cx, &[ptr(&mut at)], &[]);
    if crate::gamecpp::records::cx(cx).mContainer.is_some() {
        return 0;
    }
    // EEGetUnitsInRectangle(area, units, EEAnyUnit(), true)
    let [bottom, left, right, top] = near_area(at, radius);
    let mut units = Vec::new();
    ee_sim::units::uu_ffi::collect_units((left as i32, top as i32, right as i32, bottom as i32), |_| true, &mut units);
    out.extend(units);
    0
}

/// EE_CONTAGION_WORLD_IMMUNE: the unit is immune (its effect 3 played on it, CONT's record first).
pub fn ee_gamecpp_contagion_immune(unit: u64) -> i64 {
    let cx = crate::gamecpp::records::complex_of(unit as P);
    let mut effect: P = 0;
    if crate::gamecpp::gameops_direct::cx_get_effect(cx, &[3, ptr(&mut effect)], &[]) == 0 {
        return 0;
    }
    // SAFETY: the unit's record
    let id = unsafe { (*crate::gamecpp::records::un_rts(unit as P)).mUnitID };
    crate::gamecpp::calamity_capture::ee_gamecpp_capture_contagion_event(
        CG_CONTAGION_NEW as i32,
        id as i32,
        2,
        0.0,
        0.0,
    ); // CONT (TEST ONLY)
    if effect != 0 {
        crate::gamecpp::gameops_direct::eff_unit(cx, &[effect as i64, 0, 0, 0, 0], &[]);
    }
    1
}

/// EE_CONTAGION_WORLD_CALAMITY_INDEX: the calamity's index in the manager (-1: none).
pub fn ee_gamecpp_contagion_calamity_index(calamity: u64) -> i64 {
    let mut index: i32 = 0;
    let manager = super::calamity_objects::calamity_manager() as *mut c_void;
    // SAFETY: the live manager and calamity; `index` writable
    if unsafe {
        super::calamity_objects::ee_gamecpp_calamity_index(manager, calamity as P as *mut c_void, false, &mut index)
    } {
        index as i64
    } else {
        -1
    }
}

/// EE_CALAMITY_IO_CLASS: the class saved by id, or read by id and looked up.
pub fn ee_gamecpp_calamity_io_class(calamity: *mut c_void, file: *mut c_void, loading: bool) -> i32 {
    let (c, f) = (calamity as P, file as P);
    let links = crate::gamecpp::records::cal_links(c);
    if !loading {
        // SAFETY: the calamity's live class record
        let id = unsafe { (*crate::gamecpp::records::kl_fields(links.mClass as P)).mID };
        return Pf(f).write_ulong(id as u32) as i32;
    }
    let mut id: i32 = 0;
    let result = Pf(f).read_long(&mut id) as i32;
    let manager = super::calamity_objects::calamity_manager() as *mut c_void;
    links.mClass = super::calamity_objects::ee_gamecpp_calamity_class_of(manager, id as u32) as *mut _;
    result
}

/// EE_CALAMITY_IO_TILE_X / _Y: the place holder's coordinate saved as a long, or read into it.
pub fn ee_gamecpp_calamity_io_tile(calamity: *mut c_void, file: *mut c_void, loading: bool, y: bool) -> i32 {
    let tile = |c: P| {
        let t = &mut crate::gamecpp::records::cal_tail(c).mTilePlaceHolder1;
        if y {
            &mut t.mY
        } else {
            &mut t.mX
        }
    };
    if !loading {
        return Pf(file as P).write_long(*tile(calamity as P) as i32) as i32;
    }
    let mut value: i32 = 0;
    let result = Pf(file as P).read_long(&mut value) as i32;
    *tile(calamity as P) = value as u32;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_near_area_floors_each_side() {
        assert_eq!(near_area(Ge3DPoint::new(10.5, 20.25, 0.0), 2.0), [22, 8, 12, 18]);
        assert_eq!(near_area(Ge3DPoint::new(0.5, 0.5, 0.0), 1.0), [1, -1, 1, -1]);
    }
}
