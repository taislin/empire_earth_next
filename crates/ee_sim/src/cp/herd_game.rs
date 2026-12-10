//! The herd's game host (Rust's whole since player/tech round 10: herd_world.rs; was `ee_cp_herd_host`, EEHerd.cpp)
//! and the entry points `EEHerd`'s members forward to. Absent from a test binary.

#![cfg(not(test))]
// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

use std::ffi::c_void;

use super::file::SaveFile;
use super::herd::{self, EeHerdFields, EeHerdIo, EeHerdPoint, Herd, HerdHost};
use crate::units::player_save::EeUnitsPlayerSaveFn;

struct Game {
    herd: u64,
}

impl HerdHost for Game {
    fn this(&self) -> u64 {
        self.herd
    }
    fn call(&mut self, op: i32, a: u64, b: u64, io: &mut EeHerdIo) -> i64 {
        world_op(self.herd, op, a, b, io).unwrap_or_else(|| super::herd_world::cpp(self.herd, op, a, b, io))
    }
    fn animal_fields(&mut self, animal: u64) -> ee_data::tables::EeDataAnimalFields {
        (crate::host::game().ee_cp_animal_fields)(animal)
    }
    fn with_other_fields(&mut self, herd: u64, f: &mut dyn FnMut(&EeHerdFields)) {
        crate::astar::objects::with_herd_fields(herd, |fields| f(fields));
    }
}

/// The herd's operations on its area, the continent manager and the unit registry, over their Rust records (AI
/// Thread cluster round 6). `None` for the herd's other operations (herd_world.rs).
fn world_op(herd: u64, op: i32, a: u64, b: u64, io: &mut EeHerdIo) -> Option<i64> {
    use crate::astar::continent_grid::EePoint;
    use crate::astar::hull::EeHullPoint;
    use crate::astar::objects;
    use herd::*;
    let cm = crate::astar::world_view::cm();
    let (x, y) = (io.v[0], io.v[1]);
    Some(match op {
        EE_CP_HERD_RESOLVE => {
            let id = io.v[0] as u32;
            if id == u32::MAX {
                0
            } else {
                crate::units::ffi::ee_units_resolve(id) as i64
            }
        }
        EE_CP_HERD_AREA_POINT => {
            // area `a`'s `GetRandomPoint()`, x high, y low
            let p = super::town_game::ee_cp_area_random_point(std::ptr::with_exposed_provenance_mut(a as usize));
            (i64::from(p.mX as u32) << 32) | i64::from(p.mY as u32)
        }
        EE_CP_HERD_GAME_TIME => crate::cp::cp_world_read(|t| {
            crate::world::WorldView::global(t)
                .and_then(|w| w.physics().map(|_| w.game_time()))
                .map_or(-1, |g| g as i32 as i64)
        }),
        EE_CP_HERD_CONTINENT_OF | EE_CP_HERD_PHYSICAL => {
            if op == EE_CP_HERD_CONTINENT_OF && cm.is_none() {
                return Some(0);
            }
            let (ux, uy, px, py) = crate::cp::cp_world(|w| {
                crate::cp::unit_id_in(w, a).and_then(|id| w.units().get(id)).map_or((0i64, 0i64, 0.0f32, 0.0f32), |u| {
                    let m = u.physical_model.location.m;
                    (i64::from(u.rts.mTileX), i64::from(u.rts.mTileY), m[0][3], m[1][3])
                })
            });
            if op == EE_CP_HERD_PHYSICAL {
                io.f[0] = px;
                io.f[1] = py;
                0
            } else {
                let r = cm.expect("checked above");
                if (ux as u32) < r.width && (uy as u32) < r.height {
                    i64::from(r.continent_id_at(ux as i32, uy as i32))
                } else {
                    0
                }
            }
        }
        EE_CP_HERD_CONTINENT_AT => cm.map_or(0, |r| i64::from(r.continent_id_at(x as i32, y as i32))),
        EE_CP_HERD_CONTINENT => {
            let c = cm
                .and_then(|r| {
                    r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize]
                        .get(x as u16 as usize)
                        .copied()
                })
                .unwrap_or(0);
            if c == 0 {
                return Some(0);
            }
            let bounds = objects::with_area(c, |ar, _| ar.hull_bounds).unwrap_or_default();
            io.v[0] = i64::from(objects::with_continent(c, |co| co.category).unwrap_or(0));
            io.v[1] = bounds.bottom as i64;
            io.v[2] = bounds.left as i64;
            io.v[3] = bounds.right as i64;
            io.v[4] = bounds.top as i64;
            1
        }
        EE_CP_HERD_AREA => cm.map_or(0, |r| r.tables().area(io.v[0] as u32) as i64),
        EE_CP_HERD_AREA_CREATE => {
            let points: Vec<EePoint> = io
                .input
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| EePoint { x: c[0] as i64 as i32, y: c[1] as i64 as i32 })
                .collect();
            crate::astar::cm_host::area_create(herd, &points);
            0
        }
        EE_CP_HERD_NUM_TILES => objects::with_area(herd, |_, t| i64::from(t.set.size())).unwrap_or(0),
        EE_CP_HERD_CLOSEST_HULL => {
            let q = objects::with_area(herd, |ar, _| {
                crate::astar::area_ops::closest_hull_point(ar, EeHullPoint::new(x as i32, y as i32))
            })
            .unwrap_or_else(|| EeHullPoint::new(0, 0));
            io.v[0] = q.x as i64;
            io.v[1] = q.y as i64;
            0
        }
        EE_CP_HERD_HULL_DISTANCE => {
            io.f[0] =
                objects::with_two_areas(a, b, |aa, _, bb, _| crate::astar::area_ops::hull_distance_squared(aa, bb))
                    .unwrap_or(0.0);
            0
        }
        EE_CP_HERD_TILES => {
            for q in crate::astar::cm_io::area_tile_points(herd) {
                io.list.push([i64::from(q.x), i64::from(q.y), 0, 0]);
            }
            0
        }
        EE_CP_HERD_PLAYER_HERDS => {
            crate::cp::cp_world_read(|t| {
                if let Some(p) = crate::cp::cp_player_view(t, a) {
                    for i in (0..p.herds_len()).rev() {
                        io.list.push([p.herd_handle(i) as i64, 0, 0, 0]);
                    }
                }
            });
            0
        }
        EE_CP_HERD_MAP_TILE => crate::cp::cp_world_read(|t| {
            i64::from(crate::world::WorldView::global(t).and_then(|w| w.map()).and_then(|m| m.tile(x, y)).is_some())
        }),
        EE_CP_HERD_PLAYER_ID => {
            crate::cp::cp_world_read(|t| crate::cp::cp_player_view(t, a).map_or(0, |p| i64::from(p.id())))
        }
        _ => return super::herd_world::herd_op(herd, op, a, b, io),
    })
}

/// Runs `body` over the live herd identified by handle `h`. The body runs host calls that take the World, so it works
/// on a copy of the herd's record: the World keeps the record meanwhile (a nested reader, another herd's merge or a
/// unit's herd lookup, sees the herd as it was, never an empty one), and afterwards only the members the body changed
/// are written back, so a nested write to another member is kept.
fn with_herd<R>(h: u64, body: impl FnOnce(&mut Herd<'_, Game>) -> R) -> R {
    let before = crate::astar::objects::with_herd_fields(h, EeHerdFields::clone);
    let mut fields = before.clone().unwrap_or_default();
    let mut game = Game { herd: h };
    let result = {
        let mut herd = Herd::new(&mut game, &mut fields);
        body(&mut herd)
    };
    if let Some(before) = before {
        crate::astar::objects::with_herd_fields_mut(h, |stored| stored.merge_changed(&before, fields));
    }
    result
}

/// `kAIAreaHerd` (ee/EEAIKindIDs.h)
const AREA_KIND_HERD: i32 = 9;

/// `new EEHerd()`: no units, leader, target or path request, then `Clear`. Its handle (the `EEAIArea*`).
pub fn new_default() -> u64 {
    let h = crate::astar::objects::new_herd(AREA_KIND_HERD);
    with_herd(h, |x| {
        x.reset_handles();
        x.clear();
    });
    h
}

/// `new EEHerd(player, animal, id)`: its handle.
pub fn new_herd(player: u64, animal: i32, id: u16) -> u64 {
    let h = crate::astar::objects::new_herd(AREA_KIND_HERD);
    with_herd(h, |x| x.construct(player, animal, id));
    h
}

/// `delete` of a herd (0: nothing): `Clear`, then the area's hull and tile set.
pub fn delete_herd(h: u64) {
    if h == 0 {
        return;
    }
    with_herd(h, |x| x.clear());
    crate::astar::objects::delete_herd_storage(h);
}

/// Herd `h`'s record (the C++ reads `mIsActive` and `mAnimal` in place).
pub fn ee_cp_herd_record(h: u64) -> *mut EeHerdFields {
    crate::astar::objects::herd_fields_ptr(h)
}

/// The unit's herd's `AttackBack(unit, true)` (`inAll`) or `HandleUnitHit(unit)` (ActionChanged's; was the update
/// host's, EEUnitAI.cpp).
///
/// # Safety
/// `unit` a live complex unit with a herd.
pub fn unit_herd_act(unit: u64, attack_back: bool) {
    let h = crate::cp::cp_world(|w| {
        crate::cp::unit_id_in(w, unit)
            .and_then(|id| w.units().get(id))
            .map_or(0, |u| crate::ids::HerdHandle::opt_u64(u.complex.mHerd))
    });
    if attack_back {
        with_herd(h, |x| x.attack_back(unit, true));
    } else {
        with_herd(h, |x| x.handle_unit_hit(unit));
    }
}

/// `AddUnit`.
pub(crate) fn add_unit(herd: u64, unit: u64) -> bool {
    with_herd(herd, |h| h.add_unit(unit))
}

/// `RemoveUnit`.
pub(crate) fn remove_unit(herd: u64, unit: u64) -> bool {
    with_herd(herd, |h| h.remove_unit(unit))
}

/// `HasUnit`.
pub(crate) fn has_unit(herd: u64, unit: u64) -> bool {
    with_herd(herd, |h| h.has_unit(unit))
}

/// `CanTake`.
pub(crate) fn can_take(herd: u64, unit: u64, check_range: bool) -> bool {
    with_herd(herd, |h| h.can_take(unit, check_range))
}

/// `Update`.
pub(crate) fn update(herd: u64, time: u32) {
    with_herd(herd, |h| h.update(time))
}

/// `Create` (the area's override) over `tiles`.
pub(crate) fn herd_create(herd: u64, tiles: &[EeHerdPoint]) {
    with_herd(herd, |h| h.create(tiles))
}

/// `GetRandomPoint` (the area's override).
pub(crate) fn herd_random_point(herd: u64) -> EeHerdPoint {
    with_herd(herd, |h| h.random_point())
}

/// `Load` over the saved game's file (`host` its primitives).
pub(crate) fn load(herd: u64, major: u32, minor: u32, ctx: *mut c_void, host: EeUnitsPlayerSaveFn) -> i32 {
    let mut file = SaveFile::new(ctx, host);
    with_herd(herd, |h| h.load(major, minor, &mut file))
}

/// `Save`.
pub(crate) fn save(herd: u64, major: u32, minor: u32, ctx: *mut c_void, host: EeUnitsPlayerSaveFn) -> i32 {
    let mut file = SaveFile::new(ctx, host);
    with_herd(herd, |h| h.save(major, minor, &mut file))
}

/// `RepairPointers`.
pub(crate) fn repair_pointers(herd: u64, major: u32, minor: u32) -> i32 {
    with_herd(herd, |h| h.repair_pointers(major, minor))
}
