//! The continent manager's queries over a unit's class (the paths lane's round 1; was EEAIContinentManager.cpp and
//! EEComplexUnit.cpp): `CanGetTo`, `AreConnectedForUnit` with their CNTQ records (kinds 6 and 13) and
//! `EEComplexUnit::GetFootprintContinent`. The queries they make inside are the manager's own entry points
//! (`ee_astar_cmq_*`, recorded only when outermost, as the C++ calls were), the footprint the unit utilities'
//! `EEGetFootprintTiles` (its UUNT note). A planet id is assigned only when an aircraft on a space map needs it.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

/// `EEUnitClass::mDomains`' bits
pub const MOVEMENT_AIR: u8 = 1;
pub const MOVEMENT_SEA: u8 = 4;
pub const MOVEMENT_SEA_OR_SPACE: u8 = 4 | 8;
/// `kUnitCategoryPlanetSpaceship`, `kUnitTypeAirport`
pub const CATEGORY_PLANET_SPACESHIP: u64 = 0x22;
pub const TYPE_AIRPORT: u64 = 0x42;
/// `kAIPathNonSpace`: the region id kind of the land and water tiles
pub const PATH_NON_SPACE: i32 = 4;
/// the space terrain (`CanMoveOnTerrain(unit, 0xc)`)
pub const TERRAIN_SPACE: i32 = 0xc;

/// What `CanGetTo` reads of the unit and its complex unit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    /// the unit's class domains and whether it can move on space tiles
    pub domains: u8,
    pub can_space: bool,
    /// the complex unit's class: category, domains, type (None: no complex unit)
    pub complex: Option<(u64, u8, u64)>,
}

/// The world `CanGetTo` asks, in the original's order.
pub trait ReachWorld {
    /// whether both tiles are on the manager's grid
    fn on_grid(&mut self, from: (i32, i32), to: (i32, i32)) -> bool;
    /// `GetContinentAt(unit)`, `GetContinentAt(x, y)`
    fn continent_of_unit(&mut self) -> u64;
    fn continent_at(&mut self, x: i32, y: i32) -> u64;
    /// the terrain mesh's `GetIsSpaceMap()`
    fn space_map(&mut self) -> bool;
    /// the aircraft's `mPlanetID` (given one when 0)
    fn planet(&mut self) -> u16;
    /// `GetContinent(complex unit, kind)`, `GetContinent(tile, kind)`
    fn region_of_complex(&mut self, kind: i32) -> u16;
    fn region_at(&mut self, x: i32, y: i32, kind: i32) -> u16;
    /// `GetFootprintContinent(kind)` of the complex unit
    fn footprint_region(&mut self, kind: i32) -> u16;
}

/// `EEAIContinentManager::CanGetTo(unit, x, y)`'s body (`tile` the unit's).
pub fn can_get_to(w: &mut dyn ReachWorld, r: Reach, tile: (i32, i32), x: i32, y: i32) -> bool {
    if !w.on_grid(tile, (x, y)) {
        return false;
    }
    let from = w.continent_of_unit();
    let to = w.continent_at(x, y);
    let blocked = !(r.domains & MOVEMENT_AIR == 0 || r.can_space);
    if from == to && !blocked {
        return true;
    }
    let Some((category, domains, unit_type)) = r.complex else { return false };
    if category == CATEGORY_PLANET_SPACESHIP {
        return true;
    }
    if domains & MOVEMENT_SEA_OR_SPACE == 0 {
        if domains & MOVEMENT_AIR == 0 && unit_type != TYPE_AIRPORT {
            return false;
        }
        // a map without space tiles needs no planet check
        if !w.space_map() || !blocked {
            return true;
        }
        let id = if domains & MOVEMENT_AIR != 0 { w.planet() } else { w.region_of_complex(PATH_NON_SPACE) };
        id != 0 && id == w.region_at(x, y, PATH_NON_SPACE)
    } else {
        let kind = if domains & MOVEMENT_SEA != 0 { 1 } else { 3 };
        let id = w.footprint_region(kind);
        id != 0 && id == w.region_at(x, y, kind)
    }
}

/// `GetFootprintContinent(kind)`'s choice: the first non-zero region of the footprint's tiles.
pub fn first_region(regions: impl IntoIterator<Item = u16>) -> u16 {
    regions.into_iter().find(|&r| r != 0).unwrap_or(0)
}

/// Owned inputs to the reach query. The terrain, planet and footprint callbacks
/// run after the source World and all views into the unit arena have been released.
struct ReachInput {
    id: u32,
    reach: Reach,
    tile: (i32, i32),
    complex: u64,
    complex_tile: (i32, i32),
    planet: u16,
    space_map: bool,
}

impl ReachInput {
    fn read(world: &crate::World, unit: u64) -> Option<Self> {
        let u = crate::world::UnitView::from_world_handle(world, unit)?;
        let class = u.class_in(world);
        let complex = u.complex_unit_in(world);
        let reach = Reach {
            domains: class.map_or(0, |c| c.unit_class().fields.mDomains),
            can_space: class.is_some_and(|c| {
                crate::units::cls_answers::can_move_on_terrain(
                    &c.unit_class().fields,
                    u.stats().as_ref().map(|s| &s.upgrade().fields),
                    TERRAIN_SPACE,
                )
            }),
            complex: complex
                .and_then(|c| c.class_in(world))
                .map(|c| (c.category(), c.unit_class().fields.mDomains, c.unit_type())),
        };
        let tile = |v: crate::world::UnitView<'_>| {
            let (x, y) = v.tile_xy();
            (x as i32, y as i32)
        };
        Some(Self {
            id: u.id(),
            reach,
            tile: tile(u),
            complex: complex.map_or(0, |c| c.handle()),
            complex_tile: complex.map_or((0, 0), tile),
            planet: complex.filter(|c| c.is_complex()).map_or(0, |c| c.complex_fields().mPlanetID),
            space_map: world.map().is_some_and(|m| m.terrain.is_space_map()),
        })
    }
}

fn connection_flags(world: &crate::World, unit: u64) -> (i64, i32) {
    let Some(u) = crate::world::UnitView::from_world_handle(world, unit) else { return (-1, 0) };
    let flags = u.class_in(world).map_or(0, |c| {
        crate::units::cls_answers::passable_flags(
            &c.unit_class().fields,
            u.stats().as_ref().map(|s| &s.upgrade().fields),
        )
    });
    (i64::from(u.id()), flags)
}

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::astar::cm_capture::{Kind, Query};
    use crate::astar::world_view::{cm, read_world};
    use crate::world::UnitView;

    fn region(x: i32, y: i32, kind: i32) -> u16 {
        match cm() {
            Some(r) => r.region_id(x, y, kind),
            None => 0,
        }
    }

    fn continent_at(r: &crate::astar::cm::EeAStarCmRecord, x: i32, y: i32) -> u64 {
        match r.continent_id_at(x, y) {
            0 => 0,
            id => r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize]
                .get(id as usize)
                .copied()
                .unwrap_or(0),
        }
    }

    /// `GetFootprintContinent(kind)` of complex unit `unit`.
    pub fn footprint_region(unit: u64, kind: i32) -> u16 {
        let mut tiles = Vec::new();
        crate::units::uu_ffi::footprint_tiles(unit, &mut tiles);
        let Some(r) = cm() else { return 0 };
        // Keep every region query in order, even after the first hit (CNTQ capture).
        let regions: Vec<u16> = tiles.iter().map(|t| r.region_id(t[0] as i32, t[1] as i32, kind)).collect();
        first_region(regions)
    }

    struct World {
        complex: u64,
        complex_tile: (i32, i32),
        planet: u16,
        space_map: bool,
        continents: (u64, u64),
    }

    impl ReachWorld for World {
        fn on_grid(&mut self, from: (i32, i32), to: (i32, i32)) -> bool {
            let Some(r) = cm() else { return false };
            let on = |t: (i32, i32)| (t.0 as u32) < r.width && (t.1 as u32) < r.height;
            if !on(from) || !on(to) {
                return false;
            }
            // These two lookups always follow a successful grid check. Keep only
            // their values across the later terrain and planet callbacks.
            self.continents = (continent_at(r, from.0, from.1), continent_at(r, to.0, to.1));
            true
        }
        fn continent_of_unit(&mut self) -> u64 {
            self.continents.0
        }
        fn continent_at(&mut self, _x: i32, _y: i32) -> u64 {
            self.continents.1
        }
        fn space_map(&mut self) -> bool {
            self.space_map
        }
        fn planet(&mut self) -> u16 {
            if self.planet == 0 {
                self.planet = crate::units::uu_cloak::game::set_land_planet(self.complex).expect("live aircraft");
            }
            self.planet
        }
        fn region_of_complex(&mut self, kind: i32) -> u16 {
            let (x, y) = self.complex_tile;
            region(x, y, kind)
        }
        fn region_at(&mut self, x: i32, y: i32, kind: i32) -> u16 {
            region(x, y, kind)
        }
        fn footprint_region(&mut self, kind: i32) -> u16 {
            footprint_region(self.complex, kind)
        }
    }

    pub(crate) enum Destination {
        Tile(i32, i32),
        Unit(u64),
    }

    /// Resolve both ends of a combat path from the same unit generation.
    /// A vanished target does not emit a CNTQ record. Release the arena
    /// before asking for region and footprint information.
    pub(crate) fn can_get_to_unit_safe(unit: u64, destination: Destination) -> bool {
        let Some((input, (x, y), q)) = read_world(|world| {
            let tile = match destination {
                Destination::Tile(x, y) => (x, y),
                Destination::Unit(target) => {
                    let target = world.units().get_by_handle(target)?;
                    (target.rts.mTileX, target.rts.mTileY)
                }
            };
            Some((ReachInput::read(world, unit).expect("a live unit"), tile, Query::in_world(world, Kind::CanGetTo)))
        }) else {
            return false;
        };
        q.i(i64::from(input.id));
        q.i(x as i64);
        q.i(y as i64);
        let mut w = World {
            complex: input.complex,
            complex_tile: input.complex_tile,
            planet: input.planet,
            space_map: input.space_map,
            continents: (0, 0),
        };
        let result = can_get_to(&mut w, input.reach, input.tile, x, y);
        q.i(result as i64);
        result
    }

    /// `CanGetTo(unit, x, y)` with its CNTQ record.
    pub fn can_get_to_unit(unit: u64, x: i32, y: i32) -> bool {
        can_get_to_unit_safe(unit, Destination::Tile(x, y))
    }

    /// `EEAIContinentManager::UpdateWallUnit(unit, now)` with its CNTQ record (kind 24, the unit's id, `now`, the
    /// manager's state after): a finished blocking unit's or gate's footprint tiles queued for a sector rebuild and
    /// the path manager told (`SetRegionUpdates(true, now)`); nothing while the manager clears, before it has areas or
    /// without a map, nor for a foundation.
    ///
    /// # Safety
    /// `unit` a live complex unit.
    pub fn update_wall_unit(unit: u64, now: bool) {
        let (q, id, wall_info) = read_world(|world| {
            let u = UnitView::from_world_handle(world, unit);
            let id = u.as_ref().map_or(-1, |u| i64::from(u.id()));
            let info = u.map(|u| {
                let foundation = u.is_complex() && u.complex_fields().mIsFoundation;
                let c = u.class_in(world);
                (world.map().is_some(), foundation, c.is_some_and(|c| c.blocks_tile()), c.map_or(0, |c| c.category()))
            });
            (Query::in_world(world, Kind::UpdateWallUnit), id, info)
        });
        q.i(id);
        q.i(now as i64);
        if let Some(info) = wall_info {
            update_wall(unit, info, now);
        }
        if q.on() {
            if let Some(r) = cm() {
                q.state(r);
            }
        }
    }

    fn update_wall(unit: u64, (has_map, foundation, blocks, category): (bool, bool, bool, u64), now: bool) {
        let Some(r) = cm() else { return };
        if r.tables().areas.is_empty() || r.clearing || !has_map {
            return;
        }
        if foundation || (!blocks && category != crate::astar::world_view::CATEGORY_GATE) {
            return;
        }
        let mut tiles = Vec::new();
        crate::units::uu_ffi::footprint_tiles(unit, &mut tiles);
        let points: Vec<crate::astar::hull::EeHullPoint> =
            tiles.iter().map(|t| crate::astar::hull::EeHullPoint { x: t[0] as i32, y: t[1] as i32 }).collect();
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        unsafe {
            crate::world::unit_arrays::mut_at::<crate::records::EeAStarCmRecord>(
                crate::astar::world_view::cm_ptr() as usize
            )
        }
        .add_sector_tiles(&points);
        // gPathManager.SetRegionUpdates(true, now)
        crate::astar::pm::call(crate::astar::pm::PathCall::SetRegionUpdates { on: true, now });
    }

    /// Safe internal entry for `AreConnectedForUnit(unit, first, second)`.
    pub(crate) fn connected_for_unit_safe(unit: u64, (first, second): (u64, u64)) -> bool {
        read_world(|world| {
            let (id, flags) = connection_flags(world, unit);
            let q = Query::in_world(world, Kind::ConnectedForUnit);
            q.i(id);
            q.area_in(world, first);
            q.area_in(world, second);
            let result = crate::astar::cm_query::are_connected(world.areas(), first, second, flags);
            q.i(result as i64);
            result
        })
    }

    /// `AreConnectedForUnit(unit, first, second)` with its CNTQ record (the unit's passable flags; 0 without one).
    pub fn connected_for_unit(unit: u64, first: u64, second: u64) -> bool {
        connected_for_unit_safe(unit, (first, second))
    }
}

#[cfg(not(test))]
pub use game::*;

/// `EEAIContinentManager::CanGetTo(unit, x, y)`.
#[cfg(not(test))]
pub fn ee_astar_cm_can_get_to(unit: u64, x: i32, y: i32) -> bool {
    can_get_to_unit_safe(unit, Destination::Tile(x, y))
}

#[cfg(test)]
#[path = "cm_unit_tests.rs"]
mod tests;
