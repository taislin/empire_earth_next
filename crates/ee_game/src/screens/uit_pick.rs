//! Screen picks for the editor and game. Keep the point and height values
//! needed by later calls without retaining a pointer into the terrain.

use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint};

use crate::screens::game_cpp::EeScreensShimLongOut;
use crate::screens::scratch::geometry::{PICK_HEIGHT, PICK_POINT};

fn record_tile(tile: *mut c_void) {
    PICK_HEIGHT.set((!tile.is_null()).then(|| crate::gamecpp::map::tile_height(tile as usize)));
}

pub(crate) fn shim_tile_clear() {
    PICK_HEIGHT.set(None);
}
pub(crate) fn shim_tile_exists() -> bool {
    PICK_HEIGHT.get().is_some()
}
pub(crate) fn shim_point_clear() {
    PICK_POINT.set(Ge3DPoint::default());
}
pub(crate) fn shim_point_x() -> f32 {
    PICK_POINT.get().x
}
pub(crate) fn shim_point_y() -> f32 {
    PICK_POINT.get().y
}

/// A miss still supplies the fallback tile's centre at terrain height.
pub(super) fn ground_point(at: Ge2DPoint, water: bool) -> (bool, *mut c_void, Ge3DPoint) {
    let mut tile = core::ptr::null_mut();
    let mut point = Ge3DPoint::default();
    let found = crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&at).cast(),
        &mut tile,
        core::ptr::from_mut(&mut point).cast(),
        water,
    );
    (found, tile, point)
}

pub(crate) fn pick_unit_or_tile(x: f32, y: f32) {
    let (_, tile, point) = ground_point(Ge2DPoint { x, y }, false);
    PICK_POINT.set(point);
    record_tile(tile);
}

pub(super) fn ground_tile(
    at: Ge2DPoint,
    tile_x: EeScreensShimLongOut,
    tile_y: EeScreensShimLongOut,
    water: bool,
) -> (bool, *mut c_void) {
    let mut tile = core::ptr::null_mut();
    let found = crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
        core::ptr::from_ref(&at).cast(),
        &mut tile,
        tile_x.0,
        tile_y.0,
        water,
    );
    (found, tile)
}

pub(crate) fn pick_tile_xy(x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool {
    let (found, tile) = ground_tile(Ge2DPoint { x, y }, tile_x, tile_y, false);
    record_tile(tile);
    found
}

pub(crate) fn pick_map_location(x: f32, y: f32) {
    let at = Ge2DPoint { x, y };
    let map = crate::sim_driver::sim_host::world_map_and_lock().0;
    let mut point = PICK_POINT.get();
    let tile = crate::gamecpp::map_more::ee_gamecpp_mx_location_at(map as *mut c_void, &at, &mut point, false);
    PICK_POINT.set(point);
    record_tile(tile);
}
