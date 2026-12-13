//! Placement record operations. Only copyable data crosses the borrow boundary
//! into the dock, terrain and class callbacks, which may reenter the simulation.

use crate::units::ghost_body::*;
use crate::units::ghost_make::*;
use crate::units::ghost_more::*;
use crate::units::obj_fields::{ghost_id, EeUnitsGhostFields, GhostObj};
use crate::World;

impl GhostUpdate {
    pub(crate) fn apply(self, ghost: &mut GhostObj) {
        let fields = &mut ghost.fields;
        match self {
            Self::Reset => {
                // Reset leaves orientation, the overlap set and the spare word intact.
                *fields = EeUnitsGhostFields {
                    mUnitSet: fields.mUnitSet,
                    mU332: fields.mU332,
                    mAnimation: RESET_ANIMATION as i32,
                    ..Default::default()
                };
                Self::Position([0.0; 3]).apply(ghost);
            }
            Self::Position(xyz) => {
                for (row, value) in ghost.transformation.m.iter_mut().zip(xyz) {
                    row[3] = value;
                }
            }
            Self::Animation { frame, index } => {
                fields.mFrame = frame;
                fields.mAnimation = index;
            }
            Self::Tile(x, y) => {
                fields.mTileX = x;
                fields.mTileY = y;
            }
        }
    }
}

enum Edit {
    TileX(i32),
    TileY(i32),
    Height(usize, f32),
    Footprint(usize, usize, bool),
    Placeable(bool),
    CopyPlacement,
    Player(usize),
    Class(u64),
    NoMedia(bool),
    Overlap(u64),
}

fn write_in(world: &mut World, ghost: u64, edit: Edit) -> Option<i64> {
    let id = ghost_id(ghost)?;
    // Resolve class data before borrowing the target record mutably.
    match edit {
        Edit::Class(handle) => {
            let class = world.unit_classes().id_of_handle(handle);
            world.ghost_mut(id)?.fields.mUnitClass = class;
        }
        Edit::Overlap(handle) => {
            let set = world.unit_classes().by_handle(handle)?.fields.mOverlapUnitSet;
            world.ghost_mut(id)?.fields.mUnitSet = set;
        }
        Edit::TileX(x) => world.ghost_mut(id)?.fields.mTileX = x,
        Edit::TileY(y) => world.ghost_mut(id)?.fields.mTileY = y,
        Edit::Height(i, z) => *world.ghost_mut(id)?.fields.mHeights.get_mut(i)? = z,
        Edit::Footprint(x, y, on) => *world.ghost_mut(id)?.fields.mFootprint.get_mut(x)?.get_mut(y)? = on,
        Edit::Placeable(on) => world.ghost_mut(id)?.fields.mCanPlace = on,
        Edit::CopyPlacement => {
            let f = &mut world.ghost_mut(id)?.fields;
            f.mFootprint[0][0] = f.mCanPlace;
        }
        Edit::Player(handle) => {
            world.ghost_mut(id)?.fields.mPlayer = crate::units::player_objects::HumanPlayerHandle::from_raw(handle)
        }
        Edit::NoMedia(on) => world.ghost_mut(id)?.fields.mNoMedia = on,
    }
    Some(0)
}

enum Query {
    ClassAt(usize),
    Fixed(u64),
    ClassType(u64),
    ClassSize(u64),
    ClassCategory(u64),
    AirportSize,
    TileExists(i32, i32),
    Terrain(i64, i64),
    TileX,
    TileY,
    Placeable,
    NoMedia,
    UnitType,
    Category,
    TileSize,
    Complex,
    Wall(u64),
    UnitTile(u64, bool),
    Tinted(u64),
    GateDirection(u64),
    LandBuilding,
    Unblocked(i32, i32),
}

/// The last two variants defer calls until the world borrow ends.
#[derive(Debug, PartialEq)]
enum Read {
    Value(i64),
    LandBuilding(u64),
    Unblocked { player: u64, unit_type: i32, tile: u64 },
}

fn read_in(w: &World, ghost: u64, query: Query) -> Option<Read> {
    let fields = || Some(&w.ghost(ghost_id(ghost)?)?.fields);
    let class = || w.class(fields()?.mUnitClass?);
    let unit = |a| crate::units::rec::unit_in(w, a);
    Some(Read::Value(match query {
        Query::LandBuilding => return Some(Read::LandBuilding(class().map_or(0, |c| c.as_handle()))),
        Query::Unblocked(b, c) => {
            let f = fields()?;
            let tile = w.map()?.tile(i64::from(b), i64::from(c)).map_or(0, |t| t.as_handle());
            return Some(Read::Unblocked {
                player: f.mPlayer.raw() as u64,
                unit_type: w.class(f.mUnitClass?)?.fields.mUnitType as i32,
                tile,
            });
        }
        Query::ClassAt(b) => w.unit_classes().handle_at(b).unwrap_or(0) as i64,
        Query::Fixed(a) => i64::from(w.unit_classes().by_handle(a)?.fields.mMaxAngularVelocity == 0.0),
        Query::ClassType(a) => w.unit_classes().by_handle(a)?.fields.mUnitType as i32 as i64,
        Query::ClassSize(a) => w.unit_classes().by_handle(a)?.fields.mTileSize as i64,
        Query::ClassCategory(a) => w.unit_classes().by_handle(a)?.fields.mCategory as i64,
        Query::AirportSize => w
            .class(crate::ids::ClassId::new(crate::unit_ids::EEUnitTypeID::kUnitTypeAirport as u16))
            .map_or(0, |c| c.fields.mTileSize as i64),
        Query::TileExists(b, c) => i64::from(w.map()?.tile(i64::from(b), i64::from(c)).is_some()),
        Query::Terrain(b, c) => w.map().and_then(|m| m.tile(b, c)).map_or(0, |t| t.terrain_type() as i64),
        Query::TileX => i64::from(fields()?.mTileX),
        Query::TileY => i64::from(fields()?.mTileY),
        Query::Placeable => i64::from(fields()?.mCanPlace),
        Query::NoMedia => i64::from(fields()?.mNoMedia),
        Query::UnitType => class()?.fields.mUnitType as i32 as i64,
        Query::Category => class()?.fields.mCategory as i64,
        Query::TileSize => class()?.fields.mTileSize as i64,
        Query::Complex => i64::from(class()?.fields.mIsComplex),
        Query::Wall(a) => i64::from(w.class(unit(a)?.unit.mUnitClass?)?.fields.mIsWall),
        Query::UnitTile(a, x_axis) => (if x_axis { unit(a)?.rts.mTileX } else { unit(a)?.rts.mTileY }) as i64,
        Query::Tinted(a) => {
            let cx = unit(a)?.unit.mComplexUnit.and_then(|id| w.units().get(id));
            i64::from(cx.is_some_and(|v| v.complex.mIsTinted))
        }
        Query::GateDirection(a) => w.units().get(unit(a)?.unit.mComplexUnit?)?.complex.mGateDirection as i64,
    }))
}

enum Operation {
    Read(Query),
    Write(Edit),
}

pub(crate) fn ghost_view(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::world::game_hooks::{with_world, with_world_mut};
    let operation = match op {
        EE_UNITS_GHOST_SET_TILE_X => Operation::Write(Edit::TileX(b as i32)),
        EE_UNITS_GHOST_SET_TILE_Y => Operation::Write(Edit::TileY(b as i32)),
        EE_UNITS_GHOST_SET_HEIGHT => Operation::Write(Edit::Height(b as usize, f32::from_bits(c as u32))),
        EE_UNITS_GHOST_SET_FOOTPRINT => Operation::Write(Edit::Footprint(b as usize, c as usize, a != 0)),
        EE_UNITS_GHOST_SET_CAN_PLACE => Operation::Write(Edit::Placeable(b != 0)),
        EE_UNITS_GHOST_FOOTPRINT_FROM_CAN_PLACE => Operation::Write(Edit::CopyPlacement),
        EE_UNITS_GHOST_M_SET_PLAYER => Operation::Write(Edit::Player(b as usize)),
        EE_UNITS_GHOST_M_SET_CLASS => Operation::Write(Edit::Class(b as u64)),
        EE_UNITS_GHOST_M_SET_NO_MEDIA => Operation::Write(Edit::NoMedia(b != 0)),
        EE_UNITS_GHOST_SET_OVERLAP_SET => Operation::Write(Edit::Overlap(a)),
        EE_UNITS_GHOST_CLASS_AT => Operation::Read(Query::ClassAt(b as usize)),
        EE_UNITS_GHOST_CLASS_FIXED => Operation::Read(Query::Fixed(a)),
        EE_UNITS_GHOST_CLASS_TYPE => Operation::Read(Query::ClassType(a)),
        EE_UNITS_GHOST_CLASS_TILE_SIZE => Operation::Read(Query::ClassSize(a)),
        EE_UNITS_GHOST_CLASS_CATEGORY => Operation::Read(Query::ClassCategory(a)),
        EE_UNITS_GHOST_AIRPORT_TILE_SIZE => Operation::Read(Query::AirportSize),
        EE_UNITS_GHOST_TILE_EXISTS => Operation::Read(Query::TileExists(b as i32, c as i32)),
        EE_UNITS_GHOST_TILE_TERRAIN => Operation::Read(Query::Terrain(b, c)),
        EE_UNITS_GHOST_TILE_X => Operation::Read(Query::TileX),
        EE_UNITS_GHOST_TILE_Y => Operation::Read(Query::TileY),
        EE_UNITS_GHOST_CAN_PLACE => Operation::Read(Query::Placeable),
        EE_UNITS_GHOST_M_NO_MEDIA => Operation::Read(Query::NoMedia),
        EE_UNITS_GHOST_UNIT_TYPE => Operation::Read(Query::UnitType),
        EE_UNITS_GHOST_CATEGORY => Operation::Read(Query::Category),
        EE_UNITS_GHOST_TILE_SIZE => Operation::Read(Query::TileSize),
        EE_UNITS_GHOST_IS_COMPLEX => Operation::Read(Query::Complex),
        EE_UNITS_GHOST_UNIT_IS_WALL => Operation::Read(Query::Wall(a)),
        EE_UNITS_GHOST_UNIT_TILE => Operation::Read(Query::UnitTile(a, b == 0)),
        EE_UNITS_GHOST_UNIT_TINTED => Operation::Read(Query::Tinted(a)),
        EE_UNITS_GHOST_UNIT_GATE_DIRECTION => Operation::Read(Query::GateDirection(a)),
        EE_UNITS_GHOST_IS_LAND_BUILDING => Operation::Read(Query::LandBuilding),
        EE_UNITS_GHOST_TILE_UNBLOCKED => Operation::Read(Query::Unblocked(b as i32, c as i32)),
        #[cfg(not(test))]
        EE_UNITS_GHOST_FACING_QUARTER => {
            return Some(i64::from(crate::units::ucn_noted::ee_units_ucn_facing(2, b as i32, c as i32)))
        }
        #[cfg(not(test))]
        EE_UNITS_GHOST_GHOST_AT => return Some(crate::app::ghosts::at(b as usize).map_or(0, |g| g.to_raw() as i64)),
        #[cfg(not(test))]
        EE_UNITS_GHOST_M_SHUTTING_DOWN => {
            return Some(i64::from(ee_base::util::system::ee_util_shutdown_in_progress()))
        }
        #[cfg(not(test))]
        EE_UNITS_GHOST_DOCK_FACING | EE_UNITS_GHOST_SPACE_DOCK_YAW | EE_UNITS_GHOST_SPACE_DOCK_SITE_OPEN => {
            use crate::units::uu_cloak::*;
            let (x, y, player) = crate::units::obj_fields::with_ghost(ghost, |g| {
                (g.fields.mTileX, g.fields.mTileY, g.fields.mPlayer.raw() as u64)
            })?;
            return Some(match op {
                EE_UNITS_GHOST_DOCK_FACING => i64::from(crate::units::ucn_noted::ee_units_ucn_facing(0, x, y)),
                EE_UNITS_GHOST_SPACE_DOCK_YAW => {
                    i64::from(game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_YAW, 0, 0, x.into(), y.into()) as u32)
                }
                _ => i64::from(
                    game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_SITE_OPEN, player, 0, x.into(), y.into()) != 0,
                ),
            });
        }
        #[cfg(not(test))]
        EE_UNITS_GHOST_FARM_TYPE => {
            let t = crate::world::WorldRead::begin();
            let robotic = crate::tech_tree_ids::EETechTreeTechID::kTechRoboticFarmUpgrade as i64;
            let player = crate::world::PlayerView::of(&t, a)?;
            return Some(if player.tech_tree()?.node(robotic)?.researched() { 0x33a } else { 0x2a });
        }
        _ => return None,
    };
    Some(match operation {
        Operation::Write(edit) => return with_world_mut(|w| write_in(w, ghost, edit)),
        Operation::Read(query) => match with_world(|w| read_in(w, ghost, query))? {
            Read::Value(v) => v,
            #[cfg(not(test))]
            Read::LandBuilding(class) => {
                crate::units::cu_fwd_view::class_test(crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, class)
            }
            #[cfg(not(test))]
            Read::Unblocked { player, unit_type, tile } => {
                i64::from(crate::units::uu_ffi::ee_units_uu_is_tile_unblocked(player, unit_type, tile))
            }
            #[cfg(test)]
            _ => return None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_statements_fall_through_before_world_access() {
        assert_eq!(ghost_view(-1, 0, 0, 0, 0), None);
    }

    #[test]
    fn reset_preserves_rotation_and_non_placement_fields() {
        let mut g = GhostObj::default();
        g.transformation.m[0][0] = -1.0;
        g.fields.mUnitSet = 99;
        g.fields.mU332 = 12;
        let mut expected = g;
        expected.fields.mAnimation = 7;
        GhostUpdate::Tile(-4, 6).apply(&mut g);
        GhostUpdate::Animation { frame: 56, index: 7 }.apply(&mut g);
        GhostUpdate::Position([1.0, 2.0, 3.0]).apply(&mut g);
        g.fields.mHeights[143] = 42.0;
        g.fields.mFootprint[11][11] = true;
        g.fields.mCanPlace = true;
        g.fields.mNoMedia = true;
        GhostUpdate::Reset.apply(&mut g);
        assert_eq!(g, expected);
    }

    #[test]
    fn ghost_queries_resolve_in_the_supplied_world_and_reject_stale_handles() {
        let mut world = World::new();
        let mut cls = crate::world::unit_class::UnitClass::new();
        cls.fields.mTileSize = 4;
        cls.fields.mOverlapUnitSet = 17;
        let class = world.unit_classes_mut().insert(crate::ids::ClassId::new(3), cls);
        let id = world.register_ghost(GhostObj::default());
        let g = id.to_raw();
        assert_eq!(read_in(&world, g, Query::TileSize), None);
        assert_eq!(write_in(&mut world, g, Edit::Class(class)), Some(0));
        assert_eq!(write_in(&mut world, g, Edit::Overlap(class)), Some(0));
        assert_eq!(world.ghost(id).unwrap().fields.mUnitSet, 17);
        assert_eq!(read_in(&world, g, Query::TileSize), Some(Read::Value(4)));
        assert_eq!(read_in(&world, g, Query::LandBuilding), Some(Read::LandBuilding(class)));
        assert_eq!(write_in(&mut world, g, Edit::Height(usize::MAX, 0.0)), None);
        assert_eq!(write_in(&mut world, g, Edit::Footprint(12, 0, true)), None);
        world.remove_ghost(id).unwrap();
        let next = world.register_ghost(GhostObj::default());
        assert_eq!(write_in(&mut world, g, Edit::TileX(42)), None);
        assert_eq!(read_in(&world, g, Query::TileX), None);
        assert_eq!(read_in(&world, next.to_raw(), Query::TileX), Some(Read::Value(0)));
    }
}
