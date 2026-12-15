//! `RTSMap`'s own bodies (LLE round 8, from `src/RTS Engine/Map/RTSMap.cpp`; Phase 3 WP-C: backed by
//! `ee_sim::world::Map` owned by `ee_sim::World`): the construction and teardown and `Create` (the
//! tile grid's diamond of tiles and the flat mesh). Simulation code (the oracle and the editor).

use core::sync::atomic::{AtomicU32, Ordering};

use ee_sim::world::Map;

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
    crate::gamecpp::records::at_head_mut(map, 0)
}

/// Borrows the live [`Map`] at transitional handle `map`.
#[inline]
pub fn map<'a>(map: usize) -> &'a Map {
    crate::gamecpp::records::at_head_mut(map, 0)
}

/// Mutably borrows the live [`Map`] at transitional handle `map`.
#[inline]
pub fn map_mut<'a>(map: usize) -> &'a mut Map {
    crate::gamecpp::records::at_head_mut(map, 0)
}

/// Initialize the map and publish the tile size used by terrain edits.
pub fn new_map(scale: f32) -> Box<Map> {
    let map = Box::new(Map::new(scale));
    TILE_SIZE.store(map.rts.mF1955F4.to_bits(), Ordering::Relaxed);
    map
}

/// Create the tile diamond and flat mesh under one exclusive map borrow.
pub fn create(m: &mut Map, width: i32, height: i32, players: u32, create_tiles: bool) {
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
    m.reserve_tiles(count as usize);
    m.reset_grid(count as usize);
    for y in 0..size {
        if create_tiles {
            for x in 0..size {
                let slot =
                    if x >= left && x < right + 1 { m.take_next_tile(0.0).map(|(index, _)| index) } else { None };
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
    m.terrain.create_flat_mesh(width, height);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_makes_the_diamond_of_tiles() {
        let mut m = new_map(1.0);
        create(&mut m, 2, 3, 4, true);
        assert_eq!(m.rts.mSize, 5);
        assert_eq!((m.rts.mL195608, m.rts.mL195614, m.rts.mL195610, m.rts.mU19561C, m.rts.mL19560C), (2, 2, 3, 4, 6));
        assert!(m.rts.mB195620);
        assert_eq!(m.grid_len(), 25);
        assert_eq!(m.tile_array_len(), 25);
        assert_eq!(m.fields.mNextTile, 17);
        let mut dense = 0;
        for y in 0..5 {
            for x in 0..5 {
                assert_eq!(m.tile(x, y).is_some(), m.terrain.is_valid_tile(x as u32, y as u32));
                if let Some(tile) = m.tile(x, y) {
                    assert_eq!(m.array_index_of_handle(tile.as_handle()), Some(dense));
                    dense += 1;
                }
            }
        }
        assert_eq!(dense, 17);
        let rows: Vec<String> =
            (0..5).map(|y| (0..5).map(|x| if m.tile(x, y).is_some() { '#' } else { '.' }).collect()).collect();
        assert_eq!(rows, ["..##.", ".####", "#####", "####.", ".##.."]);
        // A load replaces the grid but defers filling it until tile records arrive.
        create(&mut m, 1, 1, 4, false);
        assert_eq!(m.fields.mNextTile, 0);
        assert_eq!(m.tile_array_len(), 4);
        assert!(m.tile(0, 0).is_none());
        assert_eq!(m.grid_len(), 4);
        m.clear_tiles();
        assert_eq!(m.grid_len(), 0);
        assert_eq!(tile_size(), 1.0);
    }
}
