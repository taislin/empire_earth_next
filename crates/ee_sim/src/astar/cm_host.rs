//! The continent state's host questions Rust answers itself (were EEAIContinentSave.cpp's host and
//! EEAIContinentManager.cpp's tile kinds): an area's `Contains` and `RemoveTile` (a forest's with its wood count), the
//! area kinds' `Create`, the map's size, a tile's presence, terrain, AI value, AI kind (`EEAIGetTileKind`), wall
//! (`EEAIGetTileWallID`) and wood weight (`GetResourceWeight`), over the world's views and the objects' records.
//! The rest (a town's or herd's owner, a herd's own `Create`, the region size global, the AI value's write, the
//! random stream) stays the C++'s.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::cm_io::{self, EeAStarCmIo};
use crate::astar::continent_grid::EePoint;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;
use crate::world::{MapView, TileView, WorldRead, WorldView};

const AREA_FOREST: i32 = 3;
const AREA_HERD: i32 = 9;
const RESOURCE_WOOD: i64 = 3;

fn token() -> WorldRead {
    // SAFETY: the simulation thread's reads of the live world
    crate::astar::world_view::token()
}

fn map(t: &WorldRead) -> Option<MapView<'_>> {
    WorldView::global(t).and_then(|w| w.map())
}

fn tile<'t>(t: &'t WorldRead, x: i64, y: i64) -> Option<TileView<'t>> {
    map(t).and_then(|m| m.tile(x, y))
}

/// `EEAIArea::Contains(tile)`: the hull (its HULL record), then the tile set.
pub fn contains(h: u64, x: i32, y: i32) -> bool {
    objects::with_area(h, |a, tiles| {
        crate::astar::area_ops::hull_contains(a, EeHullPoint::new(x, y)) && tiles.set.contains(EePoint { x, y })
    })
    .unwrap_or(false)
}

/// The influence table's region size (`gWorld.mInfluenceTable->mRegionSize`, 0 without one).
fn region_size() -> i32 {
    crate::astar::modifier_obj::influence_region_size() as i32
}

/// `EEAIArea::AreaCreate(tiles)`: the tile set made of them, the hull and bounds rebuilt (`UpdateHull`).
pub fn area_create_safe(h: u64, points: &[EePoint]) {
    let region = region_size();
    objects::with_area(h, |a, tiles| {
        tiles.set.create(points);
        crate::astar::area_ops::update_hull_captured(a, tiles, region);
    });
}

/// `EEAIArea::AreaCreate(tiles)`: the tile set made of them, the hull and bounds rebuilt (`UpdateHull`).
///
/// # Safety
/// `h` a live area.
pub fn area_create(h: u64, points: &[EePoint]) {
    area_create_safe(h, points);
}

/// `EEAIArea::UpdateHull()`: the hull from the tiles' extreme edge points, the bounds in the world's influence
/// table's regions (HULL 1).
pub fn update_hull(h: u64) {
    let region = region_size();
    objects::with_area(h, |a, tiles| {
        crate::astar::area_ops::update_hull_captured(a, tiles, region);
    });
}

/// `EEAIArea::AreaCreate(tiles)` for the C++ (`EEAIArea::Create` of every kind but a herd).
pub fn ee_astar_area_create_of(h: u64, points: &[EeHullPoint]) {
    let points: Vec<EePoint> = points.iter().map(|q| EePoint { x: q.x as i32, y: q.y as i32 }).collect();
    area_create_safe(h, &points);
}

/// `EEAIArea::RemoveTile(tile)` of the kind (a forest's count of the tile's wood kind drops).
pub fn remove_tile(h: u64, x: i32, y: i32) -> bool {
    let Some((removed, is_forest)) = objects::with_area(h, |a, tiles| {
        let removed = crate::astar::area_ops::remove_tile_captured(a, tiles, EeHullPoint::new(x, y));
        (removed, a.area_type == AREA_FOREST)
    }) else {
        return false;
    };
    if removed && is_forest {
        let t = token();
        let kind = crate::astar::world_view::tile_resource_kind(tile(&t, x as i64, y as i64));
        objects::with_forest(h, |f| f.remove_resource(kind));
    }
    removed
}

/// `EEAIGetTileKind(tile)`.
pub fn tile_kind(x: i32, y: i32) -> i32 {
    let t = token();
    let Some(tl) = tile(&t, x as i64, y as i64) else { return 0 };
    let r = crate::astar::world_view::cm().expect("the continent manager");
    let c = r.continent_at(x, y);
    let category = objects::with_continent(c, |rec| rec.category).unwrap_or(0);
    let flag = tl.ai_value() as i32;
    let units = crate::astar::cm_passes::tile_units(&tl);
    crate::astar::tile_kind::tile_kind(category, tl.terrain_type() as i32, flag, &units)
}

/// `EEAIGetTileWallID(tile)`: -1 off the map.
pub fn wall_id(x: i32, y: i32) -> i32 {
    let t = token();
    match tile(&t, x as i64, y as i64) {
        Some(tl) => crate::astar::tile_kind::tile_wall_id(&crate::astar::cm_passes::tile_units(&tl)),
        None => -1,
    }
}

/// `GetResourceWeight(x, y)`: 10 per wood unit on the tile.
pub fn resource_weight(x: i32, y: i32) -> i64 {
    let t = token();
    tile(&t, x as i64, y as i64).map_or(0, |tl| {
        10 * tl
            .units()
            .flatten()
            .filter(|u| u.class().is_some_and(|c| c.unit_class().fields.mResourceType as i64 == RESOURCE_WOOD))
            .count() as i64
    })
}

/// A host question Rust answers (None: the C++'s).
pub(crate) fn answer(op: i32, io: &mut EeAStarCmIo) -> Option<i64> {
    let (x, y) = (io.i[0] as i32, io.i[1] as i32);
    // SAFETY: the ops' handles are live areas of the manager or the players
    unsafe {
        Some(match op {
            cm_io::EE_ASTAR_CM_CONTAINS => contains(io.h[0], x, y) as i64,
            // a town's or herd's owner (cm_restore.rs; the game only: it reads the players)
            #[cfg(not(test))]
            cm_io::EE_ASTAR_CM_OWNER => {
                crate::astar::cm_restore::owner(io.h[0], io);
                0
            }
            cm_io::EE_ASTAR_CM_MAP_SIZE => {
                let t = token();
                map(&t).map_or(-1, |m| m.size())
            }
            cm_io::EE_ASTAR_CM_SET_AI_VALUE => {
                // `Tile::ai_value` of the map's tile (none off the map or without a map)
                crate::world::game_hooks::with_world_mut(|w| {
                    if let Some(tile) = w.map_mut().and_then(|m| m.tile_mut(x as i64, y as i64)) {
                        tile.set_ai_value(io.i[2] as i8);
                    }
                });
                0
            }
            cm_io::EE_ASTAR_CM_AI_VALUE => {
                let t = token();
                tile(&t, x as i64, y as i64).map_or(0, |tl| tl.ai_value() as i64)
            }
            crate::astar::cm_query::EE_ASTAR_CM_HAS_TILE => {
                let t = token();
                tile(&t, x as i64, y as i64).is_some() as i64
            }
            crate::astar::cm_query::EE_ASTAR_CM_FOREST_REMOVE_TILE
            | crate::astar::cm_repair::EE_ASTAR_CM_AREA_REMOVE_TILE => remove_tile(io.h[0], x, y) as i64,
            crate::astar::cm_repair::EE_ASTAR_CM_TILE_KIND => tile_kind(x, y) as i64,
            crate::astar::cm_repair::EE_ASTAR_CM_WALL_ID => wall_id(x, y) as i64,
            crate::astar::cm_repair::EE_ASTAR_CM_TERRAIN => {
                let t = token();
                tile(&t, x as i64, y as i64).map_or(-1, |tl| tl.terrain_type())
            }
            crate::astar::cm_repair::EE_ASTAR_CM_AREA_CREATE => {
                if crate::astar::objects::with_area(io.h[0], |ar, _| ar.area_type) == Some(AREA_HERD) {
                    // the herd's own (ee_sim::cp town_game.rs; was EEAIContinentSave.cpp's case)
                    #[cfg(not(test))]
                    {
                        let (area, tiles) = (
                            core::ptr::with_exposed_provenance_mut::<std::ffi::c_void>(io.h[0] as usize),
                            core::ptr::with_exposed_provenance(io.h[1] as usize),
                        );
                        crate::cp::town_game::area_create(area, tiles, io.i[0] as usize);
                        return Some(0);
                    }
                    #[cfg(test)]
                    return None;
                }
                let p = core::ptr::with_exposed_provenance::<EeHullPoint>(io.h[1] as usize);
                let n = io.i[0] as usize;
                let points: Vec<EePoint> = if n == 0 || p.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(p, n).iter().map(|q| EePoint { x: q.x as i32, y: q.y as i32 }).collect()
                };
                area_create(io.h[0], &points);
                0
            }
            crate::astar::cm_build::EE_ASTAR_CM_RESOURCE_WEIGHT => resource_weight(x, y),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_questions_rust_answers_are_the_tile_and_area_ones() {
        // a town's or herd's owner, the region size global and the random stream stay C++
        let mut io = EeAStarCmIo::default();
        for op in [cm_io::EE_ASTAR_CM_OWNER, cm_io::EE_ASTAR_CM_REGION_SIZE, cm_io::EE_ASTAR_CM_SET_REGION_SIZE] {
            assert_eq!(answer(op, &mut io), None);
        }
    }
}
