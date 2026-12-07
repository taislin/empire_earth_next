//! The town's game host (Rust's whole: town_world.rs; the area's draws herd_world.rs `area_draw`) and the entry
//! points `EETown`'s members forward to. Absent from a test binary.

#![cfg(not(test))]

use std::ffi::c_void;

use super::herd::{EeHerdIo, EeHerdPoint};
use super::town::{EeTownFields, Town, TownHost, TownIo};

struct Game {
    town: u64,
    area: u64,
}

impl TownHost for Game {
    fn call(&mut self, f: &mut EeTownFields, op: i32, a: u64, b: u64, io: &mut TownIo) -> i64 {
        if let Some(r) = area_op(self.area, op, a, io) {
            return r;
        }
        let _ = b;
        super::town_world::town_op(self.town, f, op, a, io).unwrap_or(0)
    }
    fn area(&mut self, op: i32, v: &[i64]) -> (i64, EeHerdIo) {
        let mut io = EeHerdIo::default();
        io.v[..v.len()].copy_from_slice(v);
        if let Some(r) = super::herd_world::area_op(self.area, op, &mut io) {
            return (r, io);
        }
        let r = super::herd_world::area_draw(op, &io);
        (r, io)
    }
}

/// The town's operations on its area and the continent manager, over their Rust records (AI Thread cluster round
/// 6; once EETown.cpp's): the tiles, the hull, the continents. `None` for the town's other operations (town_world.rs).
fn area_op(area: u64, op: i32, a: u64, io: &mut TownIo) -> Option<i64> {
    use super::town::*;
    use crate::astar::continent_grid::EePoint;
    use crate::astar::hull::EeHullPoint;
    use crate::astar::objects;
    let (x, y) = (io.v[0], io.v[1]);
    let p = EeHullPoint::new(x as i32, y as i32);
    let cm = crate::astar::world_view::cm();
    Some(match op {
        EE_CP_TOWN_NUM_TILES => objects::with_area(area, |_, tiles| i64::from(tiles.set.size())).unwrap_or(0),
        EE_CP_TOWN_HULL_CONTAINS => {
            objects::with_area(area, |rec, _| i64::from(crate::astar::area_ops::hull_contains(rec, p))).unwrap_or(0)
        }
        EE_CP_TOWN_HULL_POINTS => {
            let pts: Vec<(i64, i64)> =
                objects::with_area(area, |rec, _| rec.hull_points().iter().map(|q| (q.x as i64, q.y as i64)).collect())
                    .unwrap_or_default();
            for (qx, qy) in pts {
                io.list.push([qx, qy, 0, 0]);
            }
            0
        }
        EE_CP_TOWN_TILE_INSERT => {
            objects::with_area(area, |_, tiles| tiles.set.insert(EePoint { x: x as i32, y: y as i32 }));
            0
        }
        EE_CP_TOWN_TILE_CONTAINS => {
            objects::with_area(area, |_, tiles| i64::from(tiles.set.contains(EePoint { x: x as i32, y: y as i32 })))
                .unwrap_or(0)
        }
        EE_CP_TOWN_TILE_REMOVE => {
            objects::with_area(area, |_, tiles| tiles.set.remove(EePoint { x: x as i32, y: y as i32 }));
            0
        }
        EE_CP_TOWN_TILES => {
            let target = if a != 0 { a } else { area };
            let mut points = Vec::new();
            objects::with_area(target, |_, tiles| {
                tiles.set.points(ee_base::sparse::set::PointList::All(1), &mut points);
            });
            for q in points {
                io.list.push([i64::from(q.x), i64::from(q.y), 0, 0]);
            }
            0
        }
        EE_CP_TOWN_CREATE => {
            let points: Vec<EePoint> = io.input.iter().map(|&(x, y)| EePoint { x, y }).collect();
            crate::astar::cm_host::area_create(area, &points);
            0
        }
        EE_CP_TOWN_SET_HULL => {
            let points: Vec<EeHullPoint> = io.input.iter().map(|&(x, y)| EeHullPoint::new(x, y)).collect();
            objects::with_area(area, |rec, _| crate::astar::area_ops::set_hull_points(rec, &points));
            0
        }
        EE_CP_TOWN_CLEAR_HULL => {
            objects::with_area(area, |rec, _| rec.clear_hull());
            0
        }
        EE_CP_TOWN_CLOSEST_HULL => {
            let q = objects::with_area(area, |rec, _| crate::astar::area_ops::closest_hull_point(rec, p))
                .unwrap_or_default();
            io.v[0] = q.x as i64;
            io.v[1] = q.y as i64;
            0
        }
        EE_CP_TOWN_CONTINENT_AT => cm.map_or(0, |r| i64::from(r.continent_id_at(x as i32, y as i32))),
        EE_CP_TOWN_CONNECTED => {
            let Some(r) = cm else { return Some(0) };
            for id in crate::astar::cm_queries::adjacent_ids(r, x as u16, true) {
                io.list.push([i64::from(id), 0, 0, 0]);
            }
            0
        }
        EE_CP_TOWN_CONTINENT => {
            let c = cm.and_then(|r| {
                r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(x as u16 as usize).copied()
            });
            let c = c.unwrap_or(0);
            if c == 0 {
                return Some(-1);
            }
            if y != 0 {
                let (mut this, mut other) = (EeHullPoint::new(0, 0), EeHullPoint::new(0, 0));
                // SAFETY: `c` and `area` are live areas on the simulation thread.
                io.v[2] = i64::from(crate::astar::area_continent::ee_astar_area_closest_points_of(
                    c, area, &mut this, &mut other,
                ));
                io.v[3] = this.x as i64;
                io.v[4] = this.y as i64;
                io.v[5] = other.x as i64;
                io.v[6] = other.y as i64;
            }
            objects::with_continent(c, |r| i64::from(r.category)).unwrap_or(0)
        }
        _ => return None,
    })
}

fn with_town<R>(town: u64, area: u64, f: *mut EeTownFields, body: impl FnOnce(&mut Town<'_, Game>) -> R) -> R {
    let mut game = Game { town, area };
    // SAFETY: `town` is the live `EETown*` whose area is `area` and record `f`
    let mut t = Town::new(&mut game, unsafe { &mut *f });
    body(&mut t)
}

/// `EETown::AddUnit`.
pub(crate) fn add_unit(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields, unit: u64) -> bool {
    with_town(town as u64, area as u64, f, |t| t.add_unit(unit))
}

/// `EETown::RemoveUnit`.
pub(crate) fn remove_unit(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields, unit: u64) -> bool {
    with_town(town as u64, area as u64, f, |t| t.remove_unit(unit))
}

/// `EETown::CanTake`.
pub(crate) fn can_take(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields, unit: u64) -> bool {
    with_town(town as u64, area as u64, f, |t| t.can_take(unit))
}

/// `EETown::Merge` of the town `other` (its record `o`).
pub fn ee_cp_town_merge(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields, other: u64, o: &EeTownFields) {
    let o = *o;
    with_town(town as u64, area as u64, f, |t| t.merge(other, &o))
}

/// `EETown::Reset`.
pub(crate) fn reset(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields) {
    with_town(town as u64, area as u64, f, |t| t.reset())
}

/// `EETown::UpdateNearWater`.
pub(crate) fn update_near_water(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields) -> bool {
    with_town(town as u64, area as u64, f, |t| t.update_near_water())
}

/// `EETown::RefreshPatrolGroup`.
pub fn ee_cp_town_refresh_patrol_group(town: *mut c_void, area: *mut c_void, f: *mut EeTownFields) {
    with_town(town as u64, area as u64, f, |t| t.refresh_patrol_group())
}

/// `EEAIArea::GetRandomPoint` (slot +0x20, by the area's kind: the town's, the herd's, the rectangle area's, else the
/// area's own). Was EEAIRectangleArea.cpp's.
pub fn ee_cp_area_random_point(area: *mut c_void) -> EeHerdPoint {
    use crate::astar::cm::EeAStarCmTable;
    use crate::astar::objects::{area_kind_of, town_fields_ptr, AreaKind};
    let h = area as u64;
    let p = match area_kind_of(h) {
        Some(AreaKind::Town) => return with_town(h, h, town_fields_ptr(h), |t| t.random_point()),
        Some(AreaKind::Herd) => return super::herd_game::herd_random_point(h),
        Some(AreaKind::Cm(EeAStarCmTable::RectangleAreas)) => crate::astar::cm_world::ee_astar_rect_random_point(h),
        _ => crate::astar::cm_world::ee_astar_area_random_point(h),
    };
    EeHerdPoint { mX: p.x as _, mY: p.y as _ }
}

/// `EEAIArea::Create` (slot +0x08): the area made of the `n` tiles (a herd's: its own). Was EEAIRectangleArea.cpp's.
pub(crate) fn area_create(area: *mut c_void, tiles: *const EeHerdPoint, n: usize) {
    use crate::astar::objects::{area_kind_of, AreaKind};
    let h = area as u64;
    // SAFETY: live area and `n` points; a herd point is a hull point (two longs)
    unsafe {
        if area_kind_of(h) == Some(AreaKind::Herd) {
            let slice = if n == 0 { &[][..] } else { std::slice::from_raw_parts(tiles, n) };
            super::herd_game::herd_create(h, slice);
        } else {
            let slice = if n == 0 || tiles.is_null() { &[][..] } else { std::slice::from_raw_parts(tiles.cast(), n) };
            crate::astar::cm_host::ee_astar_area_create_of(h, slice);
        }
    }
}

/// `new EETown(player, id)`: allocated in `AreaTable`, the record value-initialized with its owner, then the
/// constructor's body. Its handle (the `EEAIArea*`).
pub fn new_town(player: u64, id: i32) -> u64 {
    let h = crate::astar::objects::new_town_storage(player);
    crate::astar::objects::with_area(h, |a, _| a.area_type = 5); // kAIAreaTown
    with_town(h, h, crate::astar::objects::town_fields_ptr(h), |t| {
        t.set_town_id(id);
        t.reset();
    });
    h
}

/// `delete` of a town (0: nothing): `Reset`, then the area's hull and tile set.
///
/// # Safety
/// `h` 0 or a live town from [`new_town`], not used after.
pub fn delete_town(h: u64) {
    if h == 0 {
        return;
    }
    let o = std::ptr::with_exposed_provenance_mut(h as usize);
    let f = crate::astar::objects::town_fields_ptr(h);
    reset(o, o, f);
    crate::astar::objects::delete_town_storage(h);
}

/// Town `h`'s record (`mPatrolGroup` etc.).
pub fn ee_cp_town_record(h: u64) -> *mut EeTownFields {
    crate::astar::objects::town_fields_ptr(h)
}
