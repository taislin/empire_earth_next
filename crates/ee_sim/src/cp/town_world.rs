//! The town host's bodies over the world (AI Thread cluster round 7; were EETown.cpp's, whole since player/tech round 7):
//! a building's facts (`EeTownUnit`), `IsTownUnit`, the patrol group's search, making, points and release, the
//! world's flags, the constructor. The host callbacks are game-only.

// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

/// What `IsTownUnit`'s first test reads of a unit and its class.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TownUnit {
    pub has_tile: bool,
    pub family: u32,
    pub land_building: bool,
    pub category: u32,
    pub max_velocity: f32,
    pub wall: bool,
}

/// `IsTownUnit`'s first test: a placed, non-ambient, immobile land building (or category 0x13), no wall unless the
/// owner is human (`human` asked only for a wall, as the original's `||`).
pub(crate) fn town_unit_kind(u: &TownUnit, human: impl FnOnce() -> bool) -> bool {
    u.has_tile
        && u.family != 0x23
        && (u.land_building || u.category == 0x13)
        && u.max_velocity == 0.0
        && (!u.wall || human())
}

/// Search the hull and its tiles in order. A path point can be a part of
/// a complex unit. Only the first matching owner's patrol receives a reference.
fn patrol_in(w: &crate::World, town: u64, player: u64) -> Option<crate::ids::PatrolGroupId> {
    let map = w.map()?;
    let area = &w.towns().get(town)?.area.area;
    for point in area.hull_points() {
        let Some(tile) = map.tile(point.x as i64, point.y as i64) else { continue };
        for &handle in tile.units() {
            let Some(u) = crate::world::UnitView::from_world_handle(w, handle) else { continue };
            if u.class_in(w).is_some_and(|c| c.unit_type() == 0xdf)
                && u.player_in(w).map_or(0, |p| p.handle()) == player
            {
                if let Some(group) = u.complex_unit_in(w).and_then(|c| c.patrol_group_id()) {
                    return Some(group);
                }
            }
        }
    }
    None
}

#[cfg(not(test))]
pub(crate) use game::*;

#[cfg(not(test))]
pub(crate) mod game {

    use super::super::town::{EeTownFields, EeTownUnit, Point};
    use super::*;
    use crate::astar::continent_grid::EePoint;
    use crate::units::patrol_group::{game_dereference, game_set_points, reference_matching, TownPatrol};
    use crate::units::player_native::PlayerMutation;
    use crate::world::game_hooks::GameWorld;

    /// Unit `unit`'s `FindAreaTile(true, 1)` (the virtual: EEComplexUnit's for a complex unit, else EEUnit's).
    fn area_tile(unit: u64, complex: bool) -> (i32, i32) {
        if !complex {
            let (x, y) = crate::units::eu_body::game::area_tile(unit, true, 1);
            return (x as i32, y as i32);
        }
        let (x, y) =
            crate::units::cu_world::find_area_tile(&mut crate::units::cu_body::game::Game::default(), unit, true, 1);
        (x as i32, y as i32)
    }

    pub(crate) fn unit_in(owner: &dyn GameWorld, a: u64) -> Option<EeTownUnit> {
        let (id, complex, kind) = owner.inspect(|w| {
            let u = crate::world::UnitView::from_world_handle(w, a)?;
            let technology = u.class_in(w).map_or(0, |c| c.technology() as i32);
            let kind = u
                .player_in(w)
                .and_then(|p| p.player().objects.mTechnologies)
                .and_then(|tree| w.tech().tree_get(tree, technology))
                .and_then(|node| w.tech().node_data(node))
                .map_or(-1, |d| d.fields.mKind as i64);
            Some((u.unit_id(), u.is_complex(), kind))
        })?;
        // The area search re-enters the simulation. Revalidate the
        // generation and take the remaining facts only after it returns.
        let (x, y) = area_tile(a, complex);
        let (influence, is_wall, unit_type, player) = owner.inspect(|w| {
            let u = crate::world::UnitView::from_world_id(w, id?)?;
            let c = u.class_in(w)?;
            Some((c.unit_class().fields.mInfluence, c.wall(), c.unit_type(), u.player_in(w).map_or(0, |p| p.handle())))
        })?;
        Some(EeTownUnit {
            influence: influence as i32,
            wonder: kind == 4,
            wall: is_wall,
            unit_type: unit_type as i32,
            area_x: x,
            area_y: y,
            player,
        })
    }
    pub(crate) fn new_patrol_in(owner: &dyn GameWorld, f: &mut EeTownFields) {
        let player = f.mPlayer.raw() as u64;
        f.mPatrolGroup = Some(owner.update(|w| TownPatrol(player).apply_in(w)));
    }
    pub(crate) fn set_patrol(f: &EeTownFields, points: &[Point]) {
        let player = f.mPlayer.raw() as u64;
        let pairs: Vec<(i64, i64)> = points.iter().map(|&(x, y)| (x as i64, y as i64)).collect();
        game_set_points(f.mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw), &pairs, player);
    }
    pub(crate) fn drop_patrol(f: &mut EeTownFields) {
        if let Some(g) = f.mPatrolGroup.take() {
            game_dereference(g.to_raw());
        }
    }
    /// `IsTownUnit`: a town's building (`town_unit_kind`) whose area tile is on the map and on a land continent.
    pub(crate) fn is_town_unit_in(owner: &dyn GameWorld, unit: u64) -> bool {
        let Some(complex) = owner.inspect(|w| {
            let u = crate::world::UnitView::from_world_handle(w, unit)?;
            let c = u.class_in(w)?;
            let facts = TownUnit {
                has_tile: u.tile_in(w).is_some(),
                family: c.family() as u32,
                land_building: c.land_building(),
                category: c.category() as u32,
                max_velocity: c.unit_class().fields.mMaxVelocity,
                wall: c.wall(),
            };
            town_unit_kind(&facts, || u.player_in(w).is_some_and(|p| !p.player().objects.mHumanPlayer.is_null()))
                .then_some(u.is_complex())
        }) else {
            return false;
        };
        let (x, y) = area_tile(unit, complex);
        owner.inspect(|w| {
            let Some(r) = crate::astar::world_view::RegisteredManager::in_world(w).record() else { return false };
            if !((x as u32) < r.width && (y as u32) < r.height) {
                return false;
            }
            let id = r.continent_id_at_in(w, EePoint { x, y });
            if id == 0 {
                return false;
            }
            let c = r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(id as usize).copied();
            match c {
                Some(c) if c != 0 => w.areas().continent(c).is_some_and(|o| o.rec.category == 1),
                _ => false,
            }
        })
    }

    /// `FindPatrolGroup` (0xac116): an own path point's group on a hull vertex, referenced.
    pub(crate) fn find_patrol(town: u64, f: &mut EeTownFields) {
        if f.mPatrolGroup.is_some() {
            return;
        }
        let player = f.mPlayer.raw() as u64;
        f.mPatrolGroup = reference_matching(|w| patrol_in(w, town, player));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patrol_uses_the_first_matching_path_point_in_the_town_world() {
        use crate::ids::{ClassId, PatrolGroupId, PlayerId};
        use crate::world::{Map, Player, Unit, UnitClass};

        let mut w = crate::World::new();
        let owner = PlayerId::new(1).unwrap();
        w.set_player(owner, Box::new(Player::new()));
        let player = w.player_handle(owner);
        let town = w.towns_mut().alloc_town(player).1;
        let hull = &mut w.towns_mut().get_mut(town).unwrap().area.area.hull;
        hull.push(crate::astar::hull::EeHullPoint::new(-1, 0));
        hull.push(crate::astar::hull::EeHullPoint::new(0, 0));
        let class_id = ClassId::new(1);
        let mut class = UnitClass::new();
        class.fields.mUnitType = 0xdf;
        w.unit_classes_mut().insert(class_id, class);
        let mut map = Box::new(Map::new(1.0));
        map.rts.mSize = 1;
        map.reserve_tiles(1);
        map.reset_grid(1);
        map.set_grid_slot(0, 0, Some(0));
        let tile = map.tile_mut(0, 0).unwrap();
        for i in [2, 1] {
            let mut root = Box::new(Unit::new(true));
            root.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            root.complex.mPatrolGroup = Some(PatrolGroupId::from_parts(i, 1));
            let (id, _) = w.units_mut().insert(root, false);
            let mut part = Box::new(Unit::new(false));
            part.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
            part.rts.mPlayer = Some(owner);
            part.unit.mUnitClass = Some(class_id);
            part.unit.mComplexUnit = Some(id);
            tile.add_unit_raw(w.units_mut().insert(part, false).1);
        }
        tile.add_unit_raw(0);
        w.install_map(map);
        assert_eq!(patrol_in(&w, town, player), Some(PatrolGroupId::from_parts(1, 1)));
        assert_eq!(patrol_in(&w, town, 0), None);
        assert_eq!(patrol_in(&w, 0, player), None);
    }

    #[test]
    fn a_town_unit_is_an_immobile_building_and_a_wall_only_for_humans() {
        let b =
            TownUnit { has_tile: true, family: 1, land_building: true, category: 1, max_velocity: 0.0, wall: false };
        assert!(town_unit_kind(&b, || unreachable!()));
        assert!(town_unit_kind(&TownUnit { land_building: false, category: 0x13, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { land_building: false, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { family: 0x23, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { max_velocity: 1.0, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { has_tile: false, ..b }, || unreachable!()));
        assert!(town_unit_kind(&TownUnit { wall: true, ..b }, || true));
        assert!(!town_unit_kind(&TownUnit { wall: true, ..b }, || false));
    }
}
