//! The placement's and the centres' host operations answered over the world views and the continent manager's records
//! (AI Thread cluster round 7; were `ee_cp_place_host`'s and `ee_cp_center_host`'s multi-statement cases,
//! EECPPlacement.cpp and EECPResourceCenter.cpp): a unit's facts, the player's and nature's units, the towns, a tech
//! node's kind, the tiles, the continents' shore, hull and choke points, the sort, the morale effect, the houses in a
//! rectangle, `EEComplexUnit::DistanceSquaredToUnit`. Asked before the C++ hosts by every caller
//! ([`super::place_game::host_call`]); the C++ calls left are one host case each, in the original's order. Absent
//! from a test binary but [`distance_squared_to`] and [`sort_order`].

// `c_long` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

/// unit `a`'s morale-from-buildings effect (0: none); the effect `b`'s `GetRadius()` into `f0`, `MarkDirty()`,
/// `Recount(0)`, `GetLevel()` (its kind and template's `mMaxLevel` are its records', world heads.rs)
pub const EE_CP_CENTER_MORALE_EFFECT: i32 = 116;
pub const EE_CP_CENTER_EFFECT_RADIUS: i32 = 117;
pub const EE_CP_CENTER_EFFECT_DIRTY: i32 = 118;
pub const EE_CP_CENTER_EFFECT_RECOUNT: i32 = 119;
pub const EE_CP_CENTER_EFFECT_LEVEL: i32 = 120;
/// unit `a`'s area effects: their count (`mAreaEffects.mItems.size()`), the one at `v0`
pub const EE_CP_CENTER_EFFECT_COUNT: i32 = 123;
pub const EE_CP_CENTER_EFFECT_AT: i32 = 124;
/// `kAreaEffectMoraleFromBuildings` (ee/EEAreaEffectKindIDs.h)
#[cfg(not(test))]
const AREA_EFFECT_MORALE_FROM_BUILDINGS: i64 = 5;

/// `EEComplexUnit::DistanceSquaredToUnit` (0x...: EECPResourceCenter.cpp's): from this unit's location to the other's
/// (its complex unit's location, else its tile), `dx * dx + dy * dy` in f32 as the original.
pub fn distance_squared_to(from: [f32; 3], to: Result<[f32; 3], (i32, i32)>) -> f32 {
    let (dy, dx) = match to {
        Ok(p) => (from[1] - p[1], from[0] - p[0]),
        Err((x, y)) => (from[1] - y as f32, from[0] - x as f32),
    };
    dx * dx + dy * dy
}

/// `EE_CP_PLACE_SORT`: the original's `std::sort` of (key, index) pairs by the key (MSVC's, the same order of ties);
/// the indices in their sorted order.
pub fn sort_order(keys: &[i64]) -> Vec<u32> {
    let mut pairs: Vec<(i64, u32)> = keys.iter().enumerate().map(|(i, &k)| (k, i as u32)).collect();
    crate::units::msvc_sort::sort_by(&mut pairs, |a, b| a.0 < b.0);
    pairs.into_iter().map(|p| p.1).collect()
}

fn tile_answer(world: &crate::World, x: i64, y: i64, free: bool) -> i64 {
    let Some(tile) = world.map().and_then(|map| map.tile(x, y)) else { return -1 };
    if free {
        i64::from(tile.units().is_empty())
    } else {
        i64::from(tile.terrain_type())
    }
}

/// Read the unit, class and complex-unit links from one arena. The drop-site
/// rule dispatches by category, independently of the class's placement flag.
fn unit_info_in(w: &crate::World, handle: u64) -> super::place_host::EeCpUnitInfo {
    use crate::units::{cls_dispatch, uc_is};
    let Some(u) = crate::world::UnitView::from_world_handle(w, handle) else { return Default::default() };
    let (x, y) = u.tile_xy();
    let mut i = super::place_host::EeCpUnitInfo {
        tile: [x as i32, y as i32],
        id: u.id(),
        hit_points: u.hit_points() as i32,
        resource_amount: u.resource_amount() as i32,
        resource_type: u.resource_type() as i32,
        valid: u8::from(u.valid()),
        has_tile: u8::from(u.tile_in(w).is_some()),
        has_tile_node: u8::from(u.has_tile_node()),
        player: u.player_in(w).map_or(0, |p| p.handle()),
        ..Default::default()
    };
    if let Some(c) = u.class_in(w) {
        let fields = &c.unit_class().fields;
        i.has_class = 1;
        i.unit_type = fields.mUnitType as i32;
        i.tile_size = fields.mTileSize;
        i.category = fields.mCategory as i32;
        i.family = fields.mFamily as i32;
        i.technology = fields.mTechnology;
        i.land_building = u8::from(fields.mIsLandBuildingClass);
        i.wall = u8::from(fields.mIsWall);
        i.drop_site = u8::from(uc_is::is(uc_is::EE_UNITS_UC_IS_DROP_SITE, fields, || {
            matches!(
                cls_dispatch::EE_UNIT_CLASS_BODIES[cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING]
                    .get(fields.mCategory as usize)
                    .copied(),
                Some(1 | 3)
            )
        }));
    }
    if let Some(c) = u.complex_unit_in(w) {
        i.complex = c.handle();
        let (x, y) = c.tile_xy();
        i.complex_tile = [x as i32, y as i32];
        i.complex_hit_points = c.hit_points() as i32;
        i.complex_built = u8::from(c.is_built());
        i.facing = c.facing() as u32;
        i.previous_part = w.units().handle_of_opt(c.previous_part_id());
        i.next_part = w.units().handle_of_opt(c.next_part_id());
    }
    i
}

/// The region walk, footprint reads, house predicate and final ID-based
/// duplicate removal must all observe the same map and unit arena.
fn houses_in_rect(
    world: &crate::World,
    rect: crate::units::uu_reads::TileRect,
    player: u64,
    include_built: bool,
    units: &mut Vec<u64>,
) {
    let Some(regions) = world.map().and_then(|m| m.unit_regions_ref()) else { return };
    let footprint = |handle| {
        let Some(u) = world.units().get_by_handle(handle) else { return Default::default() };
        let size = u.unit.mUnitClass.and_then(|class| world.class(class)).map_or(0, |c| c.fields.mTileSize);
        ([u.rts.mTileX, u.rts.mTileY], u.rts.mUnitID, size)
    };
    let keep = |handle| {
        crate::world::UnitView::from_world_handle(world, handle).is_some_and(|u| {
            u.player_in(world).map_or(0, |p| p.handle()) == player
                && u.class_in(world).is_some_and(|c| c.unit_type() == 0x25)
                && (include_built || !u.is_built())
                && u.hit_points() > 0
        })
    };
    crate::units::uu_reads::units_in_rectangle(regions, rect, footprint, keep, units);
}

#[cfg(not(test))]
pub(crate) use game::*;

#[cfg(not(test))]
mod game {

    use super::super::place_game::{self as pg, EeCpPlaceCtx, EeCpPlaceIo};
    use super::*;
    use crate::astar::cm_io;
    use crate::world::PlayerView;

    fn push(io: &mut EeCpPlaceIo, a: i64, b: i64) {
        io.list.push([a, b]);
    }

    fn input_pairs(io: &EeCpPlaceIo) -> Vec<(i64, i64)> {
        io.input.iter().map(|p| (p[0], p[1])).collect()
    }

    /// The area effect `e`'s record (at its head's offset).
    fn cpp(ctx: &EeCpPlaceCtx, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> i64 {
        pg::host_cpp(ctx, op, a, b, io)
    }

    /// The placement's and centres' operations in Rust (`None`: the C++ host's).
    pub(crate) fn place_op(ctx: &EeCpPlaceCtx, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> Option<i64> {
        let player = ctx.player;
        let (v0, v1) = (io.v[0], io.v[1]);
        Some(match op {
            pg::EE_CP_PLACE_EPOCH
            | pg::EE_CP_PLACE_RANGE
            | pg::EE_CP_CENTER_EFFECT_TEMPLATES
            | pg::EE_CP_PLACE_TECH_KIND
            | pg::EE_CP_PLACE_OWN_UNITS
            | pg::EE_CP_PLACE_NATURE_UNITS
            | pg::EE_CP_PLACE_TOWNS => crate::cp::cp_world(|w| {
                let nature = op == pg::EE_CP_PLACE_NATURE_UNITS;
                let owner = if nature {
                    crate::ids::PlayerId::from_index(0).and_then(|id| w.player(id))
                } else {
                    w.player_by_handle(player)
                };
                let tree = owner.and_then(|p| p.objects.mTechnologies);
                match op {
                    pg::EE_CP_PLACE_EPOCH => {
                        tree.and_then(|id| w.tech().tree(id)).map_or(0, |t| t.mCurrentEpoch as i64)
                    }
                    pg::EE_CP_PLACE_TECH_KIND => {
                        let Some(id) = tree.and_then(|t| w.tech().tree_get(t, v0 as i32)) else { return 0 };
                        io.v[0] = w.tech().node_data(id).map_or(0, |d| d.fields.mKind as i64);
                        1
                    }
                    pg::EE_CP_PLACE_RANGE | pg::EE_CP_CENTER_EFFECT_TEMPLATES => {
                        let upgrade = owner
                            .and_then(|pl| pl.objects.upgrades.get(v0 as i32 as usize))
                            .and_then(|&h| w.upgrade(h));
                        if op == pg::EE_CP_PLACE_RANGE {
                            io.f[0] = upgrade.map_or(0.0, |u| u.fields.mRange);
                        } else {
                            let templates = upgrade.map_or([0; 4], |u| u.fields.mAreaEffectTemplates);
                            for (k, &id) in templates.iter().enumerate() {
                                io.v[k] = i64::from(id as u32);
                            }
                        }
                        0
                    }
                    pg::EE_CP_PLACE_OWN_UNITS | pg::EE_CP_PLACE_NATURE_UNITS => {
                        let Some(pl) = owner else { return 0 };
                        for u in PlayerView::from_player(pl).units_in(w) {
                            push(io, u.handle() as i64, 0);
                        }
                        i64::from(nature)
                    }
                    pg::EE_CP_PLACE_TOWNS => {
                        let Some(pl) = owner else { return 0 };
                        let p = PlayerView::from_player(pl);
                        for k in 0..p.towns_len() {
                            let town = p.town_handle(k);
                            if town == 0 {
                                push(io, -1, 0);
                                continue;
                            }
                            let Some(row) = w.towns().get(town) else {
                                push(io, 0, 0);
                                continue;
                            };
                            let center = row.area.area.hull_center;
                            push(
                                io,
                                i64::from(row.town.mContinent),
                                ((center.x as u32 as u64) << 32 | center.y as u32 as u64) as i64,
                            );
                        }
                        0
                    }
                    _ => unreachable!(),
                }
            }),
            pg::EE_CP_PLACE_UNIT_INFO
            | pg::EE_CP_PLACE_UNITS_IN_RECT
            | pg::EE_CP_PLACE_TILE_TERRAIN
            | pg::EE_CP_PLACE_MAP_TILE_TERRAIN
            | pg::EE_CP_PLACE_TILE_FREE => crate::cp::cp_world(|w| match op {
                pg::EE_CP_PLACE_UNIT_INFO => {
                    io.unit = unit_info_in(w, a);
                    0
                }
                pg::EE_CP_PLACE_UNITS_IN_RECT => {
                    let rect = (v0 as i32, v1 as i32, io.v[2] as i32, io.v[3] as i32);
                    let mut units = io.input.iter().map(|p| p[0] as u64).collect();
                    houses_in_rect(w, rect, player, io.v[4] == 1, &mut units);
                    io.list.extend(units.into_iter().map(|u| [u as i64, 0]));
                    0
                }
                _ => tile_answer(w, v0, v1, op == pg::EE_CP_PLACE_TILE_FREE),
            }),
            pg::EE_CP_PLACE_SHORE_NEXT_TO => {
                let mut tiles = input_pairs(io);
                let id = v0 as u16;
                let shore =
                    crate::astar::objects::with_continent(a, |c| c.lists().map_or(Vec::new(), |l| l.shore().to_vec()))
                        .unwrap_or_default();
                let cm = crate::astar::world_view::cm();
                for t in shore.iter().rev() {
                    if id == 0 || cm.is_some_and(|r| crate::astar::cm_queries::is_next_to_area(r, t.x, t.y, id)) {
                        tiles.push((t.x as i64, t.y as i64));
                    }
                }
                for (x, y) in tiles {
                    push(io, x, y);
                }
                0
            }
            pg::EE_CP_PLACE_SHORE_TILES => {
                let tiles: Vec<(i64, i64)> = crate::astar::objects::with_continent(a, |c| {
                    c.lists().map_or(&[][..], |l| l.shore()).iter().map(|p| (p.x as i64, p.y as i64)).collect()
                })
                .unwrap_or_default();
                for (x, y) in tiles {
                    push(io, x, y);
                }
                0
            }
            pg::EE_CP_PLACE_HULL_CENTER => {
                let c = crate::astar::objects::with_area(a, |ar, _| ar.hull_center).unwrap_or_default();
                io.v[0] = c.x as i64;
                io.v[1] = c.y as i64;
                0
            }
            pg::EE_CP_PLACE_CHOKE_POINTS => {
                let Some(r) = crate::astar::world_view::cm() else { return Some(0) };
                let mut chokes: Vec<u64> = Vec::new();
                crate::astar::cm_queries::choke_points(r, v0 as u16, true, &mut chokes);
                for c in chokes {
                    push(io, c as i64, 0);
                }
                0
            }
            pg::EE_CP_PLACE_HULL_BOUNDS => {
                let b = crate::astar::objects::with_area(a, |ar, _| ar.hull_bounds).unwrap_or_default();
                io.v[0] = b.left as i64;
                io.v[1] = b.top as i64;
                io.v[2] = b.right as i64;
                io.v[3] = b.bottom as i64;
                0
            }
            pg::EE_CP_PLACE_CHOKE_TILES => {
                for p in cm_io::area_tile_points(a) {
                    push(io, p.x as i64, p.y as i64);
                }
                0
            }
            // the first of unit `a`'s area effects that is a morale from buildings one (EECPResourceCenter.cpp's
            // EECPRCMoraleEffect), 0 for none
            EE_CP_CENTER_MORALE_EFFECT => {
                let n = cpp(ctx, EE_CP_CENTER_EFFECT_COUNT, a, 0, &mut pg::place_io());
                (0..n)
                    .map(|i| {
                        let mut q = pg::place_io();
                        q.v[0] = i;
                        cpp(ctx, EE_CP_CENTER_EFFECT_AT, a, 0, &mut q)
                    })
                    .find(|&e| {
                        (crate::host::game().ee_screens_ae_kind)(e as usize) as i64 == AREA_EFFECT_MORALE_FROM_BUILDINGS
                    })
                    .unwrap_or(0)
            }
            // the id of the path area at tile (v0, v1), 0 for none (GetPathAreaAt's CNTQ record as the C++ asked it)
            pg::EE_CP_PLAYER_PATH_AREA_ID => {
                let Some(r) = crate::astar::world_view::cm() else { return Some(0) };
                let area = r.area_at(crate::astar::cm_queries::CmArea::PathArea, v0 as i32, v1 as i32);
                if area == 0 {
                    0
                } else {
                    crate::astar::objects::with_path_area(area, |p| i64::from(p.id)).unwrap_or(0)
                }
            }
            pg::EE_CP_CENTER_DISTANCE_TO_UNIT => {
                io.f[0] = distance_squared_to_unit(a, b);
                0
            }
            pg::EE_CP_CENTER_MORALE_RADIUS => {
                let e = cpp(ctx, EE_CP_CENTER_MORALE_EFFECT, a, 0, &mut pg::place_io()) as u64;
                if e == 0 {
                    return Some(0);
                }
                let mut q = pg::place_io();
                cpp(ctx, EE_CP_CENTER_EFFECT_RADIUS, 0, e, &mut q);
                io.f[0] = q.f[0];
                1
            }
            pg::EE_CP_CENTER_MORALE_RECOUNT => {
                let e = cpp(ctx, EE_CP_CENTER_MORALE_EFFECT, a, 0, &mut pg::place_io()) as u64;
                if e == 0 {
                    return Some(0);
                }
                cpp(ctx, EE_CP_CENTER_EFFECT_DIRTY, 0, e, &mut pg::place_io());
                cpp(ctx, EE_CP_CENTER_EFFECT_RECOUNT, 0, e, &mut pg::place_io());
                io.v[0] = cpp(ctx, EE_CP_CENTER_EFFECT_LEVEL, 0, e, &mut pg::place_io());
                io.v[1] = (crate::host::game().ee_screens_ae_max_level)(e as usize) as i64;
                let mut q = pg::place_io();
                cpp(ctx, EE_CP_CENTER_EFFECT_RADIUS, 0, e, &mut q);
                io.f[0] = q.f[0];
                1
            }
            _ => return None,
        })
    }

    /// `EEComplexUnit::DistanceSquaredToUnit(other)` of the complex unit `unit`.
    pub(crate) fn distance_squared_to_unit(unit: u64, other: u64) -> f32 {
        let (from, to) = crate::cp::cp_world(|w| {
            let units = w.units();
            let from = crate::cp::unit_id_in(w, unit).and_then(|id| units.get(id)).map_or([0.0; 3], |u| {
                let m = u.physical_model.location.m;
                [m[0][3], m[1][3], m[2][3]]
            });
            let to = crate::cp::unit_id_in(w, other).and_then(|id| units.get(id)).map_or(Err((0, 0)), |o| {
                if let Some(c) = o.unit.mComplexUnit.and_then(|cid| units.get(cid)) {
                    let m = c.physical_model.location.m;
                    Ok([m[0][3], m[1][3], m[2][3]])
                } else {
                    Err((o.rts.mTileX, o.rts.mTileY))
                }
            });
            (from, to)
        });
        distance_squared_to(from, to)
    }

    /// `EEComplexUnit::DistanceSquaredToUnit`.
    pub fn ee_cp_distance_squared_to_unit(unit: u64, other: u64) -> f32 {
        distance_squared_to_unit(unit, other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn house_search_keeps_input_and_deduplicates_large_buildings_by_id() {
        use crate::ids::{ClassId, PlayerId};
        use crate::world::{Map, Player, Unit, UnitClass};

        let mut w = crate::World::new();
        let owner = PlayerId::new(1).unwrap();
        w.set_player(owner, Box::new(Player::new()));
        let player = w.player_handle(owner);
        let class_id = ClassId::new(1);
        let mut class = UnitClass::new();
        class.fields.mUnitType = 0x25;
        class.fields.mTileSize = 2;
        w.unit_classes_mut().insert(class_id, class);
        let mut map = Box::new(Map::new(1.0));
        map.init_unit_regions(2, 4);
        let mut house = |id, x, built, health| {
            let mut u = Box::new(Unit::new(true));
            u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            u.rts.mPlayer = Some(owner);
            u.rts.mUnitID = id;
            u.rts.mTileX = x;
            u.rts.mTileY = 2;
            u.unit.mUnitClass = Some(class_id);
            u.unit.mHitPoints = health;
            u.complex.mIsBuilt = built;
            let h = w.units_mut().insert(u, false).1;
            map.unit_regions_mut().unwrap().footprint(x, 2, 2, h, true);
            h
        };
        let unfinished = house(2, 3, false, 1);
        let built = house(1, 4, true, 2);
        house(3, 3, false, 0);
        house(4, 5, false, 2);
        w.install_map(map);
        let rect = (3, 2, 4, 2);
        let mut found = Vec::new();
        houses_in_rect(&w, rect, player, false, &mut found);
        assert_eq!(found, [unfinished]);
        houses_in_rect(&w, rect, 0, true, &mut found);
        assert_eq!(found, [unfinished]);
        houses_in_rect(&w, rect, player, true, &mut found);
        assert_eq!(found, [built, unfinished]);
    }

    #[test]
    fn placement_resolves_class_and_complex_links_in_the_supplied_arena() {
        let mut w = crate::World::new();
        let cid = crate::ids::ClassId::new(1);
        let mut class = crate::world::UnitClass::new();
        class.fields.mUnitType = crate::unit_ids::EEUnitTypeID::kUnitTypeMechZeusPrototype as u32;
        class.fields.mTechnology = 703;
        w.unit_classes_mut().insert(cid, class);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.unit.mUnitClass = Some(cid);
        unit.rts.mTileX = 9;
        unit.unit.mHitPoints = 100;
        let (id, h) = w.units_mut().insert(unit, false);
        w.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
        let info = unit_info_in(&w, h);
        assert_eq!((info.tile[0], info.technology, info.drop_site), (9, 703, 1));
        assert_eq!((info.complex, info.complex_hit_points), (h, 100));
        assert_eq!(unit_info_in(&w, 0), Default::default());
    }

    #[test]
    fn placement_reads_only_the_supplied_map() {
        let mut w = crate::World::new();
        assert_eq!(tile_answer(&w, 0, 0, true), -1);
        let mut map = Box::new(crate::world::Map::new(1.0));
        map.rts.mSize = 1;
        map.reserve_tiles(1);
        map.reset_grid(1);
        map.set_grid_slot(0, 0, Some(0));
        map.tile_mut(0, 0).unwrap().set_terrain_type(7);
        w.install_map(map);
        assert_eq!(tile_answer(&w, 0, 0, false), 7);
        assert_eq!(tile_answer(&w, 0, 0, true), 1);
        assert_eq!(tile_answer(&w, -1, 0, false), -1);
    }

    #[test]
    fn the_distance_is_squared_in_the_ground_plane() {
        assert_eq!(distance_squared_to([1.0, 2.0, 9.0], Ok([4.0, 6.0, 0.0])), 25.0);
        assert_eq!(distance_squared_to([1.5, 2.0, 0.0], Err((1, 3))), 1.25);
    }

    #[test]
    fn the_sort_keeps_msvc_ties_and_orders_by_key() {
        assert_eq!(sort_order(&[3, 1, 2]), vec![1, 2, 0]);
        assert_eq!(sort_order(&[]), Vec::<u32>::new());
        let order = sort_order(&[5, 5, 1]);
        assert_eq!(order[0], 2);
    }
}
