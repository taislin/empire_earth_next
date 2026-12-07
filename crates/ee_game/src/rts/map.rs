//! `RTSMap`'s own bodies (LLE round 8, from `src/RTS Engine/Map/RTSMap.cpp`; Phase 3 WP-C: backed by
//! `ee_sim::world::Map` owned by `ee_sim::World`): the construction and teardown and `Create` (the
//! tile grid's diamond of tiles and the flat mesh). Simulation code (the oracle and the editor).

#[cfg(not(test))]
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, Ordering};

use ee_sim::world::Map;

ee_base::cpp_shims! {
    trait MapCpp;
    fn reserve_tiles(map: usize, count: u32) = rust::reserve_tiles;
    fn create_tile(map: usize, height: f32) -> usize = rust::create_tile;
    fn create_flat_mesh(map: usize, width: i32, height: i32) = rust::create_flat_mesh;
}

/// The calls [`MapCpp`] answers in Rust: what were the map's pure slots (EEMap's bodies, gamecpp map.rs) and the
/// mesh's Rust object.
#[cfg(not(test))]
mod rust {
    #[cfg(not(test))]
    use core::ffi::c_void;
    /// `ReserveTiles` (the slot +0x1c)
    pub fn reserve_tiles(map: usize, count: u32) {
        crate::gamecpp::map::ee_gamecpp_map_reserve_tiles(map as *mut c_void, count)
    }
    /// `CreateTile` (the slot +0x18)
    pub fn create_tile(map: usize, height: f32) -> usize {
        crate::gamecpp::map::ee_gamecpp_map_create_tile(map as *mut c_void, height) as usize
    }
    /// `mTerrainMesh.CreateFlatMesh(width, height)`
    pub fn create_flat_mesh(map: usize, width: i32, height: i32) {
        let mesh = crate::gamecpp::rast::mesh_of(map) as *mut ee_render::ge::tmobj::EeGeTerrainMesh;
        // SAFETY: the live map's mesh
        unsafe { ee_render::ge::tmobj::EeGeTerrainMesh::create_flat_mesh(mesh, width, height) }
    }
}

/// `gMapTileSize` (0x52988c: set from `mF1955F4` by the map's ctor, read by EETile::SetTerrainType).
static TILE_SIZE: AtomicU32 = AtomicU32::new(0);

/// The map's tile size (`gMapTileSize`).
pub fn tile_size() -> f32 {
    f32::from_bits(TILE_SIZE.load(Ordering::Relaxed))
}

/// Borrows the live [`Map`] at transitional handle `map`.
///
/// # Safety
/// `map` is a live `Map` owned by `World`.
#[inline]
pub unsafe fn map_ref<'a>(map: usize) -> &'a Map {
    &*(map as *const Map)
}

/// Mutably borrows the live [`Map`] at transitional handle `map`.
///
/// # Safety
/// `map` is a live `Map` owned by `World` with no aliasing references.
#[inline]
pub unsafe fn map_mut<'a>(map: usize) -> &'a mut Map {
    &mut *(map as *mut Map)
}

/// `RTSMap::RTSMap`: starting values, coloured rectangles lock, tile size copied to `gMapTileSize`.
pub fn construct(m: &mut Map, scale: f32, lock: usize) {
    *m = Map::new(scale);
    m.set_colored_rectangles_lock_handle(lock);
    TILE_SIZE.store(m.rts.mF1955F4.to_bits(), Ordering::Relaxed);
}

/// `RTSMap::Create`: the old tiles deleted, the sizes, the tile grid (`size * size`) with the tiles of the
/// diamond the map's rows cover, then the flat mesh.
#[allow(clippy::too_many_arguments)]
pub fn create<C: MapCpp>(
    c: &mut C,
    map: usize,
    m: &mut Map,
    width: i32,
    height: i32,
    players: u32,
    create_tiles: bool,
) {
    let mut right = height;
    let mut left = height - 1;
    let mut left_shrinking = true;
    let mut right_growing = true;
    m.rts.mL195608 = height - 1;
    m.rts.mL195614 = width;
    m.rts.mSize = width + height;
    m.rts.mL195610 = height;
    m.rts.mU19561C = players;
    m.rts.mL19560C = m.rts.mSize + width - 1;
    m.rts.mB195620 = true;
    m.rts.mF1955F8 = 84.0;
    m.rts.mF1955FC = 42.0;
    let size = m.rts.mSize;
    let count = size.wrapping_mul(size);
    c.reserve_tiles(map, count as u32);
    m.reset_grid(count as usize);
    for y in 0..size {
        if create_tiles {
            for x in 0..size {
                let slot = if x >= left && x < right + 1 {
                    let tile = c.create_tile(map, 0.0) as u64;
                    m.array_index_of_handle(tile).or(if tile != 0 { Some(0) } else { None })
                } else {
                    None
                };
                m.set_grid_slot(x as usize, y as usize, slot);
            }
        }
        if left_shrinking {
            if left != 0 {
                left -= 1;
            } else {
                left_shrinking = false;
            }
        } else {
            left += 1;
        }
        if right_growing {
            right += 1;
            if right == size {
                right = size - 1;
                right_growing = false;
            }
        } else {
            right -= 1;
        }
    }
    c.create_flat_mesh(map, width, height);
}

/// `RTSMap::Create` on the live map `map` (gamecpp map.rs).
///
/// # Safety
/// `map` is a live `Map`.
#[cfg(not(test))]
pub unsafe fn create_map(map: usize, width: i32, height: i32, players: u32, create_tiles: bool) {
    // SAFETY: the live `Map`
    let m = unsafe { map_mut(map) };
    create(&mut ee_base::shim::ShimFfi, map, m, width, height, players, create_tiles)
}

#[cfg(not(test))]
mod ffi {
    use super::*;

    /// `RTSMap::RTSMap`.
    ///
    /// # Safety
    /// `map` is the `Map` under construction.
    pub unsafe fn ee_rts_map_construct(map: *mut c_void, scale: f32) {
        let lock = ee_base::ts::ee_ts_section_new() as usize;
        construct(unsafe { map_mut(map as usize) }, scale, lock);
    }

    /// `RTSMap::~RTSMap`: the tiles, rectangles, runs, and lock.
    ///
    /// # Safety
    /// `map` is the `Map` being destroyed.
    pub unsafe fn ee_rts_map_destruct(map: *mut c_void) {
        let m = unsafe { map_mut(map as usize) };
        m.clear_tiles();
        m.colored_rectangles.clear();
        m.tile_runs.clear();
        let lock = m.colored_rectangles_lock_handle();
        if lock != 0 {
            unsafe { ee_base::ts::ee_ts_section_free(lock as *mut ee_base::ts::EeTsSection) };
            m.set_colored_rectangles_lock_handle(0);
        }
    }
}

#[cfg(not(test))]
pub(crate) use ffi::{ee_rts_map_construct, ee_rts_map_destruct};

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    #[test]
    fn create_makes_the_diamond_of_tiles() {
        let mut m = Map::default();
        construct(&mut m, 1.0, 0);
        let mut c = ShimFake::default();
        c.answer("create_tile", &[1; 25]);
        // width 2, height 3: size 5
        create(&mut c, 1, &mut m, 2, 3, 4, true);
        assert_eq!(m.rts.mSize, 5);
        assert_eq!((m.rts.mL195608, m.rts.mL195614, m.rts.mL195610, m.rts.mU19561C, m.rts.mL19560C), (2, 2, 3, 4, 6));
        assert!(m.rts.mB195620);
        assert_eq!(m.grid_len(), 25);
        // reserve a single tile so grid entries resolve for the shape check
        m.reserve_tiles(1);
        m.reset_grid(25);
        let mut c2 = ShimFake::default();
        let h = m.tile_by_array_index(0).unwrap().as_handle() as i64;
        c2.answer("create_tile", &[h; 25]);
        create(&mut c2, 1, &mut m, 2, 3, 4, true);
        let rows: Vec<String> =
            (0..5).map(|y| (0..5).map(|x| if m.tile(x, y).is_some() { '#' } else { '.' }).collect()).collect();
        assert_eq!(rows, ["..##.", ".####", "#####", "####.", ".##.."]);
        assert!(c.calls().contains("reserve_tiles(1, 25)"));
        assert!(c.calls().ends_with("create_flat_mesh(1, 2, 3)"));
        // a second Create replaces the grid
        create(&mut c, 1, &mut m, 1, 1, 4, false);
        assert_eq!(m.grid_len(), 4);
        m.clear_tiles();
        assert_eq!(m.grid_len(), 0);
        assert_eq!(tile_size(), 1.0);
    }
}
