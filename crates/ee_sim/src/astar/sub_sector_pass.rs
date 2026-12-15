//! `EEAIPathSubSector::IsPassable(player)` whole (was EEAIPathSubSector.cpp's, the game's leaves round 2): whether
//! the gate on a path sub-sector's tiles lets a player through, over the world views. The tiles are walked from the
//! last; a tile's first gate unit (category `kUnitCategoryGate`) becomes the gate, and a tile without one keeps the
//! gate of the tiles before it. No gate (or a dead one) passes; a side part never does; an open gate does, and a
//! closed one only for its owner or a player at peace with it, while it is unlocked.

use crate::world::view::{MapView, PlayerView, UnitView};

/// `kUnitCategoryGate`
const CATEGORY_GATE: u64 = 0x19;
/// `kActionClosed`
const ACTION_CLOSED: u32 = 15001;

/// What the test reads of a gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    pub hit_points: i64,
    /// `IsSidePart`: the last part of a linked gate, or its middle part
    pub side_part: bool,
    pub closed: bool,
    /// its owner is the player, or at peace with it
    pub friendly: bool,
    pub locked: bool,
}

/// One tile's part of the walk: `None` off the map (skipped), `Some(None)` a tile without a gate unit (the gate
/// carries over), `Some(Some(g))` a gate unit, whose complex unit is `g` (None: none).
pub type TileGate = Option<Option<Option<Gate>>>;

/// The walk over the tiles (last first), as the C++ loop.
pub fn passable(tiles: impl Iterator<Item = TileGate>) -> bool {
    let mut gate: Option<Gate> = None;
    for t in tiles {
        let Some(found) = t else { continue };
        if let Some(g) = found {
            gate = g;
        }
        let Some(g) = gate else { return true };
        if g.hit_points <= 0 {
            return true;
        }
        if !g.side_part && (!g.closed || (g.friendly && !g.locked)) {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GateCheck {
    Path,
    Wall,
}

impl GateCheck {
    /// The planners share the tile walk. Only path searches honor the gate's open command.
    fn gate(self, world: &crate::World, gate: UnitView<'_>, me: Option<PlayerView<'_>>) -> Gate {
        let part = |id| UnitView::from_world_id(world, id);
        let previous = gate.previous_part_id().and_then(part);
        let next = gate.next_part_id().and_then(part);
        let side_part = previous.is_some() && next.and_then(|n| n.next_part_id()).and_then(part).is_none();
        let closed = self == Self::Wall || gate.command_type() == ACTION_CLOSED;
        let friendly = closed
            && match (me, gate.player_in(world)) {
                (Some(me), Some(owner)) => me.handle() == owner.handle() || owner.enemy(me.id() as usize) == 0,
                // The wall planner historically compared the two handles before checking for null.
                (None, None) => self == Self::Wall,
                _ => false,
            };
        Gate { hit_points: gate.hit_points(), side_part, closed, friendly, locked: gate.complex_fields().mIsLocked }
    }

    /// Walk the live sub-sector in reverse tile order without copying its sparse array.
    pub(super) fn allows(
        self,
        world: &crate::World,
        sub: &super::objects::EeAStarSubSectorObj,
        player: Option<crate::ids::PlayerId>,
    ) -> bool {
        let Some(map) = MapView::from_world(world) else { return false };
        let me = player.and_then(|id| PlayerView::from_world(world, id));
        let tiles = &sub.tiles.set;
        passable((0..tiles.size()).rev().map(|i| {
            let point = tiles.get(i);
            let tile = map.tile(i64::from(point.x), i64::from(point.y))?;
            let unit = tile
                .units_in(world)
                .flatten()
                .find(|u| u.class_in(world).is_some_and(|c| c.category() == CATEGORY_GATE));
            Some(unit.map(|u| u.complex_unit_in(world).map(|g| self.gate(world, g, me))))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(hit_points: i64, side_part: bool, closed: bool, friendly: bool, locked: bool) -> Gate {
        Gate { hit_points, side_part, closed, friendly, locked }
    }

    #[test]
    fn open_hostile_gate_passes_a_route_but_blocks_a_wall() {
        use crate::astar::cm::EeAStarCmTable;
        use crate::astar::continent_grid::EePoint;
        use crate::ids::{ClassId, PlayerId};
        use crate::world::{Map, Player, Unit, UnitClass};

        let mut world = crate::World::new();
        let owner = PlayerId::new(2).unwrap();
        let mut enemy = Box::new(Player::new());
        enemy.rts.mPlayerID = 2;
        enemy.saved.mEnemies[1] = 1;
        world.set_player(owner, enemy);
        let mut me = Box::new(Player::new());
        me.rts.mPlayerID = 1;
        world.set_player(PlayerId::new(1).unwrap(), me);
        let class = ClassId::new(1);
        let mut gate_class = UnitClass::new();
        gate_class.fields.mCategory = CATEGORY_GATE as u32;
        world.unit_classes_mut().insert(class, gate_class);
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.rts.mPlayer = Some(owner);
        unit.unit.mUnitClass = Some(class);
        unit.unit.mHitPoints = 10;
        let (id, handle) = world.units_mut().insert(unit, false);
        world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
        let mut map = Box::new(Map::new(1.0));
        map.rts.mSize = 2;
        map.reserve_tiles(1);
        map.reset_grid(4);
        let (tile, _) = map.take_next_tile(0.0).unwrap();
        map.set_grid_slot(1, 1, Some(tile));
        map.tile_by_array_index_mut(tile as usize).unwrap().add_unit_raw(handle);
        world.install_map(map);
        let (_, sub) = world.areas_mut().alloc(EeAStarCmTable::PathSubSectors);
        world.areas_mut().sub_mut(sub).unwrap().tiles.set.create(&[EePoint { x: 1, y: 1 }]);
        let allows = |world: &crate::World, check: GateCheck| {
            check.allows(world, world.areas().sub_object(sub).unwrap(), PlayerId::new(1))
        };
        assert!(allows(&world, GateCheck::Path));
        assert!(!allows(&world, GateCheck::Wall));
        world.player_mut(owner).unwrap().saved.mEnemies[1] = 0;
        assert!(allows(&world, GateCheck::Wall));
        world.units_mut().get_mut(id).unwrap().complex.mIsLocked = true;
        assert!(!allows(&world, GateCheck::Wall));
        assert!(allows(&world, GateCheck::Path));
    }

    #[test]
    fn the_walk_as_the_cpp_loop() {
        // no tiles, or only tiles off the map: not passable
        assert!(!passable(std::iter::empty()));
        assert!(!passable([None, None].into_iter()));
        // a tile without a gate before any gate: passable
        assert!(passable([Some(None)].into_iter()));
        // a gate unit without a complex unit, or a dead gate: passable
        assert!(passable([Some(Some(None))].into_iter()));
        assert!(passable([Some(Some(Some(g(0, false, true, false, true))))].into_iter()));
        // an open gate, a closed friendly unlocked one: passable; a side part never
        assert!(passable([Some(Some(Some(g(5, false, false, false, true))))].into_iter()));
        assert!(passable([Some(Some(Some(g(5, false, true, true, false))))].into_iter()));
        assert!(!passable([Some(Some(Some(g(5, true, false, true, false))))].into_iter()));
        // closed and locked, or closed and hostile: not; the gate carries over a tile without one
        let shut = Some(Some(Some(g(5, false, true, true, true))));
        assert!(!passable([shut, Some(None), None].into_iter()));
        assert!(passable([shut, Some(Some(Some(g(5, false, false, false, false))))].into_iter()));
    }
}
