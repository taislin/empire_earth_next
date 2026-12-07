//! The random map's reads of the map it makes, its tiles, the unit classes, the players and the units it places,
//! answered by the world views (game core lane, round 17: the single-statement reads of `ee_rmap_cpp`,
//! EERandomMap.cpp, gone). Each is the C++'s expression: `GetTile`'s unsigned compare, a NULL member 0.

// c_long/c_ulong are 32 bits on Windows
#![allow(clippy::unnecessary_cast)]

use crate::world::game_hooks::with_world;

/// `f` on the map `map` (default when `map` is 0 or absent).
fn with_map<R: Default>(map: usize, f: impl FnOnce(&crate::world::map::Map) -> R) -> R {
    with_world(|w| w.map().filter(|m| map == 0 || m.as_handle() == map as u64).map_or_else(R::default, f))
}

/// The map `map`'s `GetTile((unsigned long)x, (unsigned long)y)` (0: off the map).
pub fn tile(map: usize, x: i64, y: i64) -> usize {
    with_map(map, |m| m.tile(x, y).map_or(0, |k| k.as_handle() as usize))
}

/// The map's `mL195610`, `mL195614` (its rows and columns of tiles) and `mSize`.
pub fn dimensions(map: usize) -> (i64, i64, i64) {
    with_map(map, |m| (m.rts.mL195610 as i64, m.rts.mL195614 as i64, m.size()))
}

/// The tile `tile`'s `mTerrainType`, `GetHeight()`, and its first unit (`mUnits ? mUnits->mUnit : 0`; None: no
/// unit node).
pub fn tile_state(tile: usize) -> (i32, f32, Option<usize>) {
    with_world(|w| {
        w.map()
            .and_then(|m| m.array_index_of_handle(tile as u64).and_then(|i| m.tile_by_array_index(i as usize)))
            .map_or((0, 0.0, None), |k| {
                let first = k.units().first().map(|&u| u as usize);
                (k.terrain_type() as i32, k.height(), first)
            })
    })
}

/// `EEUnitClassCount()`.
pub fn class_count() -> u32 {
    crate::world::unit_class::class_table_len() as u32
}

/// `gUnitClassTable[index]` (0: none).
pub fn class(index: i64) -> usize {
    if index < 0 {
        0
    } else {
        crate::world::unit_class::class_handle_at(index as usize).unwrap_or(0) as usize
    }
}

/// A class's members the random map reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RmapClassReads {
    pub enabled: bool,
    /// `mTileSize` (`GetTileSize()` is the member)
    pub tile_size: i32,
    pub is_wall: bool,
    pub ai_kind: i32,
    pub terrain_types: [bool; 17],
}

/// The class `class`'s members.
pub fn class_of(class: usize) -> RmapClassReads {
    crate::units::rec::with_class(class as u64, |k| {
        let f = &k.unit_class().fields;
        RmapClassReads {
            enabled: f.mIsEnabled,
            tile_size: f.mTileSize as i32,
            is_wall: f.mIsWall,
            ai_kind: f.mAIKind as i32,
            terrain_types: f.mTerrainTypes,
        }
    })
    .unwrap_or_default()
}

/// A unit's members the random map reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RmapUnitReads {
    /// `mComplexUnit` (0: none)
    pub complex: usize,
    pub player: usize,
    pub class: usize,
    pub resource_type: i32,
    pub resource_amount: i64,
    /// the complex unit's `mIsPaidFor`
    pub paid_for: bool,
}

/// The unit `unit`'s members.
pub fn unit(unit: usize) -> RmapUnitReads {
    with_world(|w| {
        w.units().get_by_handle(unit as u64).map_or(RmapUnitReads::default(), |u| {
            let complex = u.unit.mComplexUnit.and_then(|id| w.units().get(id));
            RmapUnitReads {
                complex: complex.map_or(0, |c| c.as_handle() as usize),
                player: u.rts.mPlayer.map_or(0, |p| w.player_handle(p) as usize),
                class: crate::units::rec::class_handle(u.unit.mUnitClass) as usize,
                resource_type: u.unit.mResourceType as i32,
                resource_amount: u.unit.mResourceAmount as i64,
                paid_for: complex.is_some_and(|c| c.complex.mIsPaidFor),
            }
        })
    })
}

/// `f` on the player `player` (default when `player` is 0).
fn with_player<R: Default>(player: usize, f: impl FnOnce(&crate::world::Player) -> R) -> R {
    with_world(|w| w.player_id_of_addr(player).and_then(|id| w.player(id)).map_or_else(R::default, f))
}

/// The player `player`'s `mPlayerID` and `mEnemies[id]`.
pub fn player_id(player: usize) -> i64 {
    with_player(player, |p| p.rts.mPlayerID as i64)
}

pub fn player_enemy(player: usize, id: i64) -> i64 {
    with_player(player, |p| p.saved.mEnemies.get(id as usize).copied().unwrap_or(0) as i64)
}

/// The player `player`'s `mMaxStartingCitizens`.
pub fn player_max_starting_citizens(player: usize) -> i32 {
    with_player(player, |p| p.fields.mMaxStartingCitizens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::view::with_test_world_offsets;
    use crate::world::view_tests::{addr, fake_world_offsets, fixture};

    #[test]
    fn the_map_tiles_classes_units_and_players_from_the_views() {
        let f = fixture();
        let _guard = with_test_world_offsets(fake_world_offsets(0));
        let map = f.map_addr;
        assert_eq!(dimensions(map), (7, 8, 2));
        assert_eq!(tile(map, 1, 0), 0);
        assert_eq!(tile(map, -1, 0), 0);
        let t0 = tile(map, 0, 0);
        assert_eq!(t0, f.tile_array[0]);
        assert_eq!(tile_state(t0), (1, 0.0, Some(f.tree_addr)));
        assert_eq!(tile_state(tile(map, 1, 1)), (3, 1.0, None));
        let k = addr(&*f.class);
        let c = class_of(k);
        assert_eq!((c.is_wall, c.tile_size, c.enabled), (true, 0, false));
        let soldier = unit(f.soldier_addr);
        assert_eq!((soldier.complex, soldier.class, soldier.player), (f.soldier_addr, k, f.player_addr));
        let tree = unit(f.tree_addr);
        assert_eq!((tree.complex, tree.resource_type, tree.resource_amount, tree.paid_for), (0, 2, 300, false));
        let p = f.player_addr;
        assert_eq!((player_id(p), player_enemy(p, 2), player_enemy(p, 3)), (1, 1, 0));
        assert_eq!((class_count(), class(0)), (1, k));
    }
}
