//! `EEGatherNextTree` over its C++ statements (the units' lane, round 7; was EEUGRust.cpp, GoalOp's NEXT_TREE): a
//! carried load of another type dropped; a tree without a free spot gives way to the first gatherable tree of its
//! forest on the tile line from a nearby drop site (or the gatherer) to it; another resource but an animal becomes
//! the gathered one. The search owns its nearby units and tile line so nested searches cannot overwrite either.

#![allow(clippy::unnecessary_cast)]

/// unit `a`'s `mResourceAmount`
pub const EE_UNITS_GT_RESOURCE_AMOUNT: i32 = 1;
/// unit `a`'s `mResourceType`
pub const EE_UNITS_GT_RESOURCE_TYPE: i32 = 2;
/// unit `a`'s `mResourceAmount = 0`
pub const EE_UNITS_GT_CLEAR_RESOURCE_AMOUNT: i32 = 3;
/// `ee_units_uu_spot(1, unit a, resource b, the scratch point)` (a free gather spot on the tree)
pub const EE_UNITS_GT_FREE_SPOT: i32 = 4;
/// `gContinentManager.GetForestIDAt((c, d))`
pub const EE_UNITS_GT_FOREST_ID: i32 = 5;
/// `gContinentManager.GetForests()[c]`
pub const EE_UNITS_GT_FOREST: i32 = 6;
/// forest `a`'s `GetNumTiles()`
pub const EE_UNITS_GT_FOREST_TILES: i32 = 7;
/// unit `a`'s `GetTileX()`
pub const EE_UNITS_GT_TILE_X: i32 = 8;
/// unit `a`'s `GetTileY()`
pub const EE_UNITS_GT_TILE_Y: i32 = 9;
/// the bits of complex unit `a`'s `GetLineOfSight()`
pub const EE_UNITS_GT_LINE_OF_SIGHT: i32 = 10;
/// unit `a`'s `GetPlayer()`
pub const EE_UNITS_GT_PLAYER: i32 = 13;
/// unit `a`'s class's `IsDropSite()`
pub const EE_UNITS_GT_IS_DROP_SITE: i32 = 14;
/// complex unit `a`'s `CanTake(complex b, 3)`
pub const EE_UNITS_GT_CAN_TAKE: i32 = 15;
/// The map tile at (c, d), or zero off the map.
pub const EE_UNITS_GT_MAP_TILE: i32 = 19;
/// complex unit `a`'s `CanGather(unit b, c, d, false, false)`
pub const EE_UNITS_GT_CAN_GATHER: i32 = 23;
/// complex unit `a`'s citizen class's `HasGatherPoint(a, unit b)` (its UCBD note)
pub const EE_UNITS_GT_HAS_GATHER_POINT: i32 = 24;
/// complex unit `a`'s `SetGatheredResource(unit b)`
pub const EE_UNITS_GT_SET_GATHERED: i32 = 25;
/// unit `a`'s class's `mFamily`
pub const EE_UNITS_GT_FAMILY: i32 = 26;

const RESOURCE_WOOD: i64 = 3;
const FAMILY_ANIMAL: i64 = 0x11;

/// The C++ statements of the body.
pub trait GtHost {
    /// Units near the tree in search order.
    fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64>;

    /// The tile list in traversal order, detached before the first unit callback.
    fn snapshot_units(&mut self, _tile: u64) -> Vec<u64>;

    /// one statement (`EE_UNITS_GT_*`)
    fn gt(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64;
}

fn sa<H: GtHost + ?Sized>(h: &mut H, op: i32, a: u64) -> i64 {
    h.gt(op, a, 0, 0, 0)
}
fn sab<H: GtHost + ?Sized>(h: &mut H, op: i32, a: u64, b: u64) -> i64 {
    h.gt(op, a, b, 0, 0)
}
fn scd<H: GtHost + ?Sized>(h: &mut H, op: i32, c: i64, d: i64) -> i64 {
    h.gt(op, 0, 0, c, d)
}

/// `EEGatherNextTree(unit, resource)`: the tree to gather next (0 for none).
pub fn gather_next_tree<H: GtHost + ?Sized>(h: &mut H, unit: u64, resource: u64) -> u64 {
    if sa(h, EE_UNITS_GT_RESOURCE_AMOUNT, unit) as i32 > 0
        && sa(h, EE_UNITS_GT_RESOURCE_TYPE, unit) as u32 != sa(h, EE_UNITS_GT_RESOURCE_TYPE, resource) as u32
    {
        sa(h, EE_UNITS_GT_CLEAR_RESOURCE_AMOUNT, unit);
    }
    if !(sa(h, EE_UNITS_GT_RESOURCE_TYPE, resource) == RESOURCE_WOOD
        && sab(h, EE_UNITS_GT_FREE_SPOT, unit, resource) == 0)
    {
        if sa(h, EE_UNITS_GT_FAMILY, resource) != FAMILY_ANIMAL {
            sab(h, EE_UNITS_GT_SET_GATHERED, unit, resource);
        }
        return 0;
    }
    let rx = sa(h, EE_UNITS_GT_TILE_X, resource);
    let ry = sa(h, EE_UNITS_GT_TILE_Y, resource);
    let forest_id = scd(h, EE_UNITS_GT_FOREST_ID, rx, ry) as u16;
    let forest = h.gt(EE_UNITS_GT_FOREST, 0, 0, i64::from(forest_id), 0) as u64;
    if forest == 0 || sa(h, EE_UNITS_GT_FOREST_TILES, forest) as u32 <= 1 {
        return 0;
    }
    let center = [sa(h, EE_UNITS_GT_TILE_X, resource) as i32 as f32, sa(h, EE_UNITS_GT_TILE_Y, resource) as i32 as f32];
    let radius = f32::from_bits(sa(h, EE_UNITS_GT_LINE_OF_SIGHT, unit) as u32);
    let units = h.units_in_radius(center, radius);
    let mut other = 0u64;
    let player = sa(h, EE_UNITS_GT_PLAYER, unit);
    for &candidate in units.iter().rev() {
        if sa(h, EE_UNITS_GT_PLAYER, candidate) == player
            && sa(h, EE_UNITS_GT_IS_DROP_SITE, candidate) != 0
            && sab(h, EE_UNITS_GT_CAN_TAKE, candidate, unit) != 0
        {
            other = candidate;
            break;
        }
    }
    let from = if other != 0 { other } else { unit };
    let tile = (sa(h, EE_UNITS_GT_TILE_X, from), sa(h, EE_UNITS_GT_TILE_Y, from));
    let target = (sa(h, EE_UNITS_GT_TILE_X, resource), sa(h, EE_UNITS_GT_TILE_Y, resource));
    if tile == target {
        return 0;
    }
    for [x, y] in
        ee_base::math::u2d::line_tiles([tile.0 as i32, tile.1 as i32], [target.0 as i32, target.1 as i32], 1.0)
    {
        let (x, y) = (i64::from(x), i64::from(y));
        let map_tile = scd(h, EE_UNITS_GT_MAP_TILE, x, y) as u64;
        if map_tile == 0 {
            continue;
        }
        for tree in h.snapshot_units(map_tile) {
            if tree != 0
                && sa(h, EE_UNITS_GT_RESOURCE_TYPE, tree) == RESOURCE_WOOD
                && h.gt(EE_UNITS_GT_CAN_GATHER, unit, tree, x, y) != 0
                && sab(h, EE_UNITS_GT_HAS_GATHER_POINT, unit, tree) != 0
                && scd(h, EE_UNITS_GT_FOREST_ID, x, y) as u16 == forest_id
            {
                return tree;
            }
        }
    }
    0
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;

    struct Game;

    impl GtHost for Game {
        fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
            crate::units::host_fwd::with_tile(tile, crate::world::Tile::unit_snapshot).unwrap_or_default()
        }

        fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64> {
            crate::units::uu_ffi::units_in_radius(center[0], center[1], radius)
        }

        fn gt(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
            if let Some(v) = crate::units::goal_view::gt_view(op, a, b, c, d) {
                return v;
            }
            if let Some(v) = crate::units::goal_fwd_view::gt_fwd(op, a, b, c, d) {
                return v;
            }
            match op {
                EE_UNITS_GT_FOREST_ID => {
                    let Some(r) = crate::astar::world_view::cm() else { return 0 };
                    let forest = r.area_at(crate::astar::cm_queries::CmArea::Forest, c as i32, d as i32);
                    if forest != 0 {
                        crate::astar::objects::with_forest(forest, |f| i64::from(f.id)).unwrap_or(0)
                    } else {
                        0
                    }
                }
                EE_UNITS_GT_FOREST => {
                    let Some(r) = crate::astar::world_view::cm() else { return 0 };
                    r.tables().tables[crate::astar::cm::EeAStarCmTable::Forests as usize]
                        .get(c as u16 as usize)
                        .copied()
                        .unwrap_or(0) as i64
                }
                EE_UNITS_GT_FOREST_TILES => i64::from(crate::astar::cm_io::area_tile_count(a)),
                _ => 0,
            }
        }
    }

    /// `EEGatherNextTree(unit, resource)`.
    ///
    /// # Safety
    /// Both are live units, on the simulation thread.
    pub fn ee_units_gather_next_tree(unit: u64, resource: u64) -> u64 {
        gather_next_tree(&mut Game, unit, resource)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mock {
        nearby: Vec<u64>,
        queries: Vec<([f32; 2], f32)>,
        answers: BTreeMap<(i32, u64), i64>,
        by_cd: BTreeMap<(i32, i64, i64), i64>,
        log: Vec<(i32, u64, u64, i64, i64)>,
    }

    impl GtHost for Mock {
        fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
            assert_eq!(tile, 70);
            vec![9]
        }

        fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64> {
            self.queries.push((center, radius));
            std::mem::take(&mut self.nearby)
        }

        fn gt(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
            self.log.push((op, a, b, c, d));
            if let Some(v) = self.by_cd.get(&(op, c, d)) {
                return *v;
            }
            *self.answers.get(&(op, a)).unwrap_or(&0)
        }
    }

    const UNIT: u64 = 1;
    const TREE: u64 = 2;

    #[test]
    fn another_resource_but_an_animal_is_gathered_directly() {
        let mut h = Mock::default();
        h.answers.insert((EE_UNITS_GT_RESOURCE_TYPE, TREE), 1);
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert!(h.log.iter().any(|e| e.0 == EE_UNITS_GT_SET_GATHERED && e.2 == TREE));
        h.answers.insert((EE_UNITS_GT_FAMILY, TREE), FAMILY_ANIMAL);
        h.log.clear();
        gather_next_tree(&mut h, UNIT, TREE);
        assert!(!h.log.iter().any(|e| e.0 == EE_UNITS_GT_SET_GATHERED));
    }

    #[test]
    fn a_tree_with_a_free_spot_is_kept() {
        let mut h = Mock::default();
        h.answers.insert((EE_UNITS_GT_RESOURCE_TYPE, TREE), RESOURCE_WOOD);
        h.answers.insert((EE_UNITS_GT_FREE_SPOT, UNIT), 1);
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert!(!h.log.iter().any(|e| e.0 == EE_UNITS_GT_FOREST_ID));
        assert!(h.log.iter().any(|e| e.0 == EE_UNITS_GT_SET_GATHERED && e.2 == TREE));
    }

    #[test]
    fn a_full_tree_gives_way_to_one_on_the_line() {
        let mut h = Mock::default();
        h.answers.insert((EE_UNITS_GT_RESOURCE_TYPE, TREE), RESOURCE_WOOD);
        h.answers.insert((EE_UNITS_GT_RESOURCE_TYPE, 9), RESOURCE_WOOD);
        h.answers.insert((EE_UNITS_GT_TILE_X, TREE), 10);
        h.answers.insert((EE_UNITS_GT_TILE_Y, TREE), 10);
        h.answers.insert((EE_UNITS_GT_TILE_X, UNIT), 5);
        h.answers.insert((EE_UNITS_GT_TILE_Y, UNIT), 5);
        h.by_cd.insert((EE_UNITS_GT_FOREST, 4, 0), 50);
        h.answers.insert((EE_UNITS_GT_FOREST_TILES, 50), 3);
        h.by_cd.insert((EE_UNITS_GT_FOREST_ID, 10, 10), 4);
        h.by_cd.insert((EE_UNITS_GT_FOREST_ID, 7, 7), 4);
        h.by_cd.insert((EE_UNITS_GT_MAP_TILE, 7, 7), 70);
        h.answers.insert((EE_UNITS_GT_CAN_GATHER, UNIT), 1);
        h.answers.insert((EE_UNITS_GT_HAS_GATHER_POINT, UNIT), 1);
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 9);
        let tiles: Vec<_> = h.log.iter().filter(|e| e.0 == EE_UNITS_GT_MAP_TILE).map(|e| (e.3, e.4)).collect();
        assert_eq!(tiles, [(5, 5), (6, 6), (7, 7)]);
    }

    #[test]
    fn the_last_friendly_drop_site_that_accepts_the_load_starts_the_line() {
        let mut h = Mock { nearby: vec![3, 4, 5, 6], ..Default::default() };
        h.answers.insert((EE_UNITS_GT_RESOURCE_TYPE, TREE), RESOURCE_WOOD);
        h.answers.insert((EE_UNITS_GT_TILE_X, TREE), 8);
        h.answers.insert((EE_UNITS_GT_TILE_Y, TREE), 12);
        h.answers.insert((EE_UNITS_GT_LINE_OF_SIGHT, UNIT), i64::from(7.5f32.to_bits()));
        h.by_cd.insert((EE_UNITS_GT_FOREST, 0, 0), 50);
        h.answers.insert((EE_UNITS_GT_FOREST_TILES, 50), 2);
        for unit in [3, 4, 5, 6] {
            h.answers.insert((EE_UNITS_GT_IS_DROP_SITE, unit), 1);
            h.answers.insert((EE_UNITS_GT_CAN_TAKE, unit), i64::from(unit != 5));
            h.answers.insert((EE_UNITS_GT_TILE_X, unit), unit as i64);
        }
        h.answers.insert((EE_UNITS_GT_PLAYER, 6), 77);
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert_eq!(h.queries, [([8.0, 12.0], 7.5)]);
        let tried: Vec<_> = h.log.iter().filter(|e| e.0 == EE_UNITS_GT_CAN_TAKE).map(|e| e.1).collect();
        assert_eq!(tried, [5, 4]);
        let first = h.log.iter().find(|e| e.0 == EE_UNITS_GT_MAP_TILE).unwrap();
        assert_eq!((first.3, first.4), (4, 0));
    }
}
