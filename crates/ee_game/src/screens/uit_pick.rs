//! The shells' picks answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s one-statement shims of the tile and
//! the world point under a screen point (`EEPointUnitOrTile`, `EEPointUnitOrTileXY`, the map's `GetLocationAt`: the
//! game's Rust exports) and the two scratch slots they fill (the tile, the point), and a sound object's sample id.
//! The logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint};

use crate::screens::game_cpp::EeScreensShimLongOut;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};

/// `EEScratch<EETile*>(kScratchUIShellShimTile)`.
fn tile() -> *mut *mut c_void {
    // SAFETY: a plain pointer slot
    unsafe {
        ee_screens_scratch(
            S::kScratchUIShellShimTile,
            core::mem::size_of::<usize>(),
            core::mem::align_of::<usize>(),
            None,
        ) as *mut *mut c_void
    }
}
/// `EEScratch<GE3DPoint>(kScratchShimPoint)` (its default is the zeros).
fn point() -> *mut Ge3DPoint {
    // SAFETY: a plain point slot
    unsafe {
        ee_screens_scratch(
            S::kScratchShimPoint,
            core::mem::size_of::<Ge3DPoint>(),
            core::mem::align_of::<Ge3DPoint>(),
            None,
        ) as *mut Ge3DPoint
    }
}

pub(crate) fn shim_tile_clear() {
    // SAFETY: the slot
    unsafe { *tile() = core::ptr::null_mut() }
}
pub(crate) fn shim_tile_exists() -> bool {
    // SAFETY: the slot
    unsafe { !(*tile()).is_null() }
}
pub(crate) fn shim_point_clear() {
    // SAFETY: the slot
    unsafe { *point() = Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 } }
}
pub(crate) fn shim_point_x() -> f32 {
    // SAFETY: the slot
    unsafe { (*point()).x }
}
pub(crate) fn shim_point_y() -> f32 {
    // SAFETY: the slot
    unsafe { (*point()).y }
}
pub(crate) fn shim_point_z() -> f32 {
    // SAFETY: the slot
    unsafe { (*point()).z }
}
/// `EEPointUnitOrTile(GE2DPoint(x, y), tile, point, false)`.
pub(crate) fn pick_unit_or_tile(x: f32, y: f32) {
    let at = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&at).cast::<c_void>(),
        tile(),
        point().cast(),
        false,
    );
}
/// `EEPointUnitOrTileXY(GE2DPoint(x, y), tile, *tile_x, *tile_y, false)`.
pub(crate) fn pick_tile_xy(x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool {
    let at = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
        core::ptr::from_ref(&at).cast::<c_void>(),
        tile(),
        tile_x.0,
        tile_y.0,
        false,
    )
}
/// `tile = gWorld.GetMap()->GetLocationAt(GE2DPoint(x, y), point, false)`.
pub(crate) fn pick_map_location(x: f32, y: f32) {
    let at = Ge2DPoint { x, y };
    let map = crate::sim_driver::sim_host::world_map_and_lock().0;
    let t = crate::gamecpp::map_more::ee_gamecpp_mx_location_at(map as *mut c_void, &at, point(), false);
    // SAFETY: the slot
    unsafe { *tile() = t }
}
/// `((EESoundObject*)sound)->GetSampleID()` (its member at the world layout's offset).
pub(crate) fn sound_sample_id(sound: usize) -> u32 {
    // SAFETY: a live sound object's member
    crate::preload_media::sound_sample_id(sound)
}
