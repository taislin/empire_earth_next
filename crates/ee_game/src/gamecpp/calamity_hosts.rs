//! Contagion map bounds and the calamity class and tile file operations.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_base::math::um;

use super::persistent::Pf;
use super::P;

/// The tile area a radius around a point covers (`U2DRectangle<long>`: bottom, left, right, top).
pub(super) fn near_area(at: Ge3DPoint, radius: f32) -> [i32; 4] {
    let left = um::floor(at.x - radius) as i32;
    let top = um::floor(at.y - radius) as i32;
    let right = um::floor(at.x + radius) as i32;
    let bottom = um::floor(at.y + radius) as i32;
    [bottom, left, right, top]
}

/// The class saved by id, or read by id and looked up.
pub fn ee_gamecpp_calamity_io_class(
    manager: &ee_sim::tech::calamity_record::Calamities,
    calamity: *mut c_void,
    file: *mut c_void,
    loading: bool,
) -> i32 {
    let (c, f) = (calamity as P, file as P);
    let links = crate::gamecpp::records::cal_links(c);
    if !loading {
        // SAFETY: the calamity's live class record
        let id = crate::gamecpp::records::kl_mut(links.mClass as P).mID;
        return Pf(f).write_ulong(id as u32) as i32;
    }
    let mut id: i32 = 0;
    let result = Pf(f).read_long(&mut id) as i32;
    links.mClass = super::calamity_objects::ee_gamecpp_calamity_class_of(manager, id as u32) as *mut _;
    result
}

/// The place holder's coordinate saved as a long, or read into it.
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
