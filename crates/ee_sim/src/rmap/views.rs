//! The random map's reads of the map it makes, its tiles, the unit classes, the players and the units it places,
//! answered by the world views (game core lane, round 17: the single-statement reads of `ee_rmap_cpp`,
//! EERandomMap.cpp, gone). Each is the C++'s expression: `GetTile`'s unsigned compare, a NULL member 0.

// c_long/c_ulong are 32 bits on Windows
#![allow(clippy::unnecessary_cast)]

use crate::units::rec;
use crate::units::rec::MapSource;

/// The installed map can be distinct from the most recently created one when
/// the editor tests a scenario. Resolve the requested handle on every pass.
pub(super) fn dimensions(m: &crate::world::Map) -> crate::app::map::EeAppMapDims {
    crate::app::map::EeAppMapDims {
        size: m.rts.mSize,
        l195610: m.rts.mL195610,
        l195614: m.rts.mL195614,
        ..Default::default()
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct TileSample {
    pub terrain_type: i32,
    pub height: f32,
}

pub(super) fn tile(map: usize, x: i64, y: i64) -> Option<TileSample> {
    MapSource::Installed(map as u64).read(|_, m| {
        let tile = m.tile(x, y)?;
        Some(TileSample { terrain_type: tile.terrain_type(), height: tile.height() })
    })?
}

/// A specific player's tile centre, or the map centre for player zero.
/// The centre is rounded differently when looking up its elevation.
pub(super) fn start_location(map: usize, position: Option<[f32; 2]>, characteristics: Option<u32>) -> [f32; 3] {
    let point = |size: i32| match position {
        Some([x, y]) => {
            let (x, y) = (x + 0.5, y + 0.5);
            (x, y, super::math::floor_unsigned(x) as i64, super::math::floor_unsigned(y) as i64)
        }
        None => {
            let middle = (size as f32 + 1.0) * 0.5;
            (middle, middle, (size / 2) as i64, (size / 2) as i64)
        }
    };
    let locate = |m: &crate::world::Map| {
        let (x, y, i, j) = point(m.size() as i32);
        [x, y, m.tile(i, j).map_or(0.0, |tile| tile.height())]
    };
    // Publish only a completed attempt. In the editor the active map
    // receiving the flags may differ from the map used for elevation.
    if let Some(flags) = characteristics {
        let active = MapSource::Active(0).edit(|m| {
            m.fields.mMapCharacteristics = flags;
            (m.as_handle() == map as u64).then(|| locate(m))
        });
        if let Some(location) = active.flatten() {
            return location;
        }
    }
    MapSource::Installed(map as u64).read(|_, m| locate(m)).unwrap_or_else(|| {
        let (x, y, _, _) = point(0);
        [x, y, 0.0]
    })
}

/// The generator uses the table size, including empty slots. Keep script
/// names separate so no class or name handle survives a game callback.
pub(super) fn classes(
    table: &crate::world::UnitClassTable,
    names: &mut Vec<(Vec<u8>, i32, u32)>,
) -> Vec<Option<Class>> {
    (0..table.len())
        .map(|i| {
            let c = table.at(i)?;
            if c.fields.mIsEnabled {
                if let Some(name) = super::rmv::script_name(c.name_ustring().text_bytes()) {
                    names.push((name, i as i32, c.fields.mTileSize.max(1) as u32));
                }
            }
            let kinds = crate::units::kinds::class_kinds_of(c.fields.mCategory as u32);
            Some(Class {
                placement: super::game::EeRmapGameClass {
                    tile_size: c.fields.mTileSize,
                    is_wall: c.fields.mIsWall as u8,
                    is_land_citizen: u8::from(kinds & crate::units::kinds::EE_CLASS_KIND_LAND_CITIZEN != 0),
                    transport_capacity: c.fields.mTransportCapacity,
                    epoch: c.fields.mEpoch,
                },
                terrain_types: c.fields.mTerrainTypes,
                transport_capacity: c.fields.mTransportCapacity,
                epoch: c.fields.mEpoch,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Class {
    pub placement: super::game::EeRmapGameClass,
    pub terrain_types: [bool; 17],
    /// `mTransportCapacity` (a start's landfall ships take the citizens aboard)
    pub transport_capacity: i32,
    /// `mEpoch` (the town start skips a building past the game's start epoch)
    pub epoch: i32,
}

/// Created units report only the fields the placement pass consumes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Placement {
    pub complex: usize,
    pub resource_type: i32,
    pub resource_amount: i64,
}

impl Placement {
    pub(super) fn read(units: &crate::world::unit::Units, u: &crate::world::unit::Unit) -> Self {
        Self {
            complex: units.handle_of_opt(u.unit.mComplexUnit) as usize,
            resource_type: u.unit.mResourceType as i32,
            resource_amount: u.unit.mResourceAmount as i64,
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Occupant {
    pub complex: usize,
    pub player: usize,
    pub ai_kind: i32,
}

/// An occupied tile is never a free wall site, even if the first unit has
/// gone stale. Resolve owner and class without releasing the tile's world.
pub(super) fn wall_site(map: usize, x: i64, y: i64) -> Option<(i32, Option<Occupant>)> {
    MapSource::Installed(map as u64).read(|world, m| {
        let tile = m.tile(x, y)?;
        let occupied = tile.units().first().map(|&handle| {
            let Some(u) = world.units().get_by_handle(handle as u64) else { return Occupant::default() };
            Occupant {
                complex: world.units().handle_of_opt(u.unit.mComplexUnit) as usize,
                player: rec::player_handle_in(world, u.rts.mPlayer) as usize,
                ai_kind: u.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, |c| c.fields.mAIKind as i32),
            }
        });
        Some((tile.terrain_type(), occupied))
    })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::view_tests::fixture;

    #[test]
    fn the_map_tiles_classes_units_and_players_from_the_views() {
        let f = fixture();
        let map = f.map_addr;
        let dims = MapSource::Installed(map as u64).read(|_, m| dimensions(m)).unwrap();
        assert_eq!((dims.l195610, dims.l195614, dims.size), (7, 8, 2));
        assert_eq!(tile(map, 1, 0), None);
        assert_eq!(tile(map, -1, 0), None);
        assert_eq!(tile(map, 0, 0), Some(TileSample { terrain_type: 1, height: 0.0 }));
        assert_eq!(tile(map, 1, 1), Some(TileSample { terrain_type: 3, height: 1.0 }));
        assert_eq!(start_location(map, None, None), [1.5, 1.5, 1.0]);
        assert_eq!(start_location(map, Some([0.6, 0.6]), Some(3)), [1.1, 1.1, 1.0]);
        assert_eq!(start_location(map, Some([1.0, 0.0]), None), [1.5, 0.5, 0.0]);
        assert_eq!(tile(usize::MAX, 0, 0), None);
        assert!(MapSource::Installed(u64::MAX).read(|_, m| dimensions(m)).is_none());
        let mut names = Vec::new();
        let slots =
            MapSource::Installed(map as u64).read(|arena, _| classes(arena.unit_classes(), &mut names)).unwrap();
        let c = slots[0].unwrap();
        assert_eq!((c.placement.is_wall, c.placement.tile_size), (1, 0));
        assert_eq!(
            crate::units::uc_create::ClassProfile::read(rec::ClassRef::at(0).unwrap()).unwrap().handle,
            f.class_addr as u64
        );
        let (_, tree_site) = wall_site(map, 0, 0).unwrap();
        assert!(tree_site.is_some());
        assert_eq!(wall_site(map, 1, 1), Some((3, None)));
        crate::world::game_hooks::with_world(|world| {
            let units = world.units();
            let soldier = units.get_by_handle(f.soldier_addr as u64).unwrap();
            assert_eq!(Placement::read(units, soldier).complex, f.soldier_addr);
            assert_eq!(rec::player_handle_in(world, soldier.rts.mPlayer) as usize, f.player_addr);
            let tree = Placement::read(units, units.get_by_handle(f.tree_addr as u64).unwrap());
            assert_eq!((tree.complex, tree.resource_type, tree.resource_amount), (0, 2, 300));
        });
        assert!(names.is_empty()); // disabled class
        assert!(slots.get(1).is_none());
        assert!(slots.get(u32::MAX as usize).is_none());
    }

    #[test]
    fn script_names_keep_sparse_indices_and_clamp_small_tiles() {
        let mut w = crate::World::new();
        let mut unit_class = crate::world::UnitClass::new();
        unit_class.fields.mIsEnabled = true;
        unit_class.fields.mTileSize = 0;
        unit_class.set_name_bytes(b"Animal Herd");
        w.unit_classes_mut().insert(crate::ids::ClassId::new(4), unit_class);
        let mut names = Vec::new();
        let slots = classes(w.unit_classes(), &mut names);
        assert_eq!(slots.len(), 5);
        assert!(slots[3].is_none());
        assert_eq!(slots[4].unwrap().placement.tile_size, 0);
        assert_eq!(names, [(b"AnimalHerd".to_vec(), 4, 1)]);
    }
}
