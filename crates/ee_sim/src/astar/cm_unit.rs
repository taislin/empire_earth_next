//! The continent manager's queries over a unit's class (the paths lane's round 1; was EEAIContinentManager.cpp and
//! EEComplexUnit.cpp): `CanGetTo`, `AreConnectedForUnit` with their CNTQ records (kinds 6 and 13) and
//! `EEComplexUnit::GetFootprintContinent`. The queries they make inside are the manager's own entry points
//! (`ee_astar_cmq_*`, recorded only when outermost, as the C++ calls were), the footprint the unit utilities'
//! `EEGetFootprintTiles` (its UUNT note). What stays C++ is the terrain mesh's space-map flag and the planet id an
//! aircraft without one is given (`ee_astar_cm_unit_host`).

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

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::astar::cm_capture::Query;
    use crate::astar::cm_queries::are_connected;
    use crate::astar::world_view::{cm, unit_view};
    use crate::world::{UnitView, WorldRead};

    fn token() -> WorldRead {
        // SAFETY: the simulation thread's reads of the live world
        crate::astar::world_view::token()
    }

    fn region(x: i32, y: i32, kind: i32) -> u16 {
        match cm() {
            Some(r) => r.region_id(x, y, kind),
            None => 0,
        }
    }

    fn continent_at(x: i32, y: i32) -> u64 {
        let Some(r) = cm() else { return 0 };
        if (x as u32) >= r.width || (y as u32) >= r.height {
            return 0;
        }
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
        crate::units::uu_ffi::unit_tiles(0, unit, &mut tiles);
        let regions: Vec<u16> = tiles.iter().map(|t| region(t[0] as i32, t[1] as i32, kind)).collect();
        first_region(regions)
    }

    struct World {
        unit: u64,
        complex: u64,
        complex_tile: (i32, i32),
        tile: (i32, i32),
    }

    impl ReachWorld for World {
        fn on_grid(&mut self, from: (i32, i32), to: (i32, i32)) -> bool {
            let Some(r) = cm() else { return false };
            let on = |t: (i32, i32)| (t.0 as u32) < r.width && (t.1 as u32) < r.height;
            on(from) && on(to)
        }
        fn continent_of_unit(&mut self) -> u64 {
            continent_at(self.tile.0, self.tile.1)
        }
        fn continent_at(&mut self, x: i32, y: i32) -> u64 {
            continent_at(x, y)
        }
        fn space_map(&mut self) -> bool {
            (crate::host::game().ee_astar_cm_unit_host)(0, 0) != 0
        }
        fn planet(&mut self) -> u16 {
            (crate::host::game().ee_astar_cm_unit_host)(1, self.complex) as u16
        }
        fn region_of_complex(&mut self, kind: i32) -> u16 {
            let (x, y) = self.complex_tile;
            region(x, y, kind)
        }
        fn region_at(&mut self, x: i32, y: i32, kind: i32) -> u16 {
            region(x, y, kind)
        }
        fn footprint_region(&mut self, kind: i32) -> u16 {
            let _ = self.unit;
            footprint_region(self.complex, kind)
        }
    }

    /// Safe internal entry for `CanGetTo(unit, x, y)` with its CNTQ record.
    pub(crate) fn can_get_to_unit_safe(unit: u64, (x, y): (i32, i32)) -> bool {
        let t = token();
        let u = unit_view(&t, unit).expect("a live unit");
        let q = Query::new(6);
        q.i(u.id() as i64);
        q.i(x as i64);
        q.i(y as i64);
        let can_space = |v: &UnitView<'_>| {
            let Some(c) = v.class() else { return false };
            let stats = v.stats();
            crate::units::cls_answers::can_move_on_terrain(
                &c.unit_class().fields,
                stats.as_ref().map(|s| &s.upgrade().fields),
                TERRAIN_SPACE,
            )
        };
        let domains = u.class().map_or(0, |c| c.unit_class().fields.mDomains);
        let complex = u.complex_unit();
        let r = Reach {
            domains,
            can_space: can_space(&u),
            complex: complex
                .and_then(|c| c.class())
                .map(|c| (c.category(), c.unit_class().fields.mDomains, c.unit_type())),
        };
        let (tx, ty) = u.tile_xy();
        let complex_tile = complex.map_or((0, 0), |c| {
            let (cx, cy) = c.tile_xy();
            (cx as i32, cy as i32)
        });
        let mut w = World { unit, complex: u.complex_unit_handle(), complex_tile, tile: (tx as i32, ty as i32) };
        let result = can_get_to(&mut w, r, (tx as i32, ty as i32), x, y);
        q.i(result as i64);
        result
    }

    /// `CanGetTo(unit, x, y)` with its CNTQ record.
    ///
    /// # Safety
    /// `unit` a live unit.
    pub fn can_get_to_unit(unit: u64, x: i32, y: i32) -> bool {
        can_get_to_unit_safe(unit, (x, y))
    }

    /// `EEAIContinentManager::UpdateWallUnit(unit, now)` with its CNTQ record (kind 24, the unit's id, `now`, the
    /// manager's state after): a finished blocking unit's or gate's footprint tiles queued for a sector rebuild and
    /// the path manager told (`SetRegionUpdates(true, now)`); nothing while the manager clears, before it has areas or
    /// without a map, nor for a foundation.
    ///
    /// # Safety
    /// `unit` a live complex unit.
    pub fn update_wall_unit(unit: u64, now: bool) {
        let q = Query::new(24);
        let (id, wall_info) = {
            let t = token();
            let u = unit_view(&t, unit);
            let id = u.as_ref().map_or(-1, |u| i64::from(u.id()));
            let info = u.map(|u| {
                let map = crate::world::WorldView::global(&t).and_then(|w| w.map()).is_some();
                let foundation = u.is_complex() && u.complex_fields().mIsFoundation;
                let c = u.class();
                (map, foundation, c.is_some_and(|c| c.blocks_tile()), c.map_or(0, |c| c.category()))
            });
            (id, info)
        };
        q.i(id);
        q.i(now as i64);
        if let Some(info) = wall_info {
            update_wall(unit, info, now);
        }
        if q.on() {
            if let Some(r) = cm() {
                crate::astar::cm_queries::cntq_state(r);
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
        crate::units::uu_ffi::unit_tiles(0, unit, &mut tiles);
        let points: Vec<crate::astar::hull::EeHullPoint> =
            tiles.iter().map(|t| crate::astar::hull::EeHullPoint { x: t[0] as i32, y: t[1] as i32 }).collect();
        crate::world::unit_arrays::mut_at::<crate::records::EeAStarCmRecord>(
            crate::astar::world_view::cm_ptr() as usize
        )
        .add_sector_tiles(&points);
        // gPathManager.SetRegionUpdates(true, now)
        crate::astar::pm::call(crate::astar::pm::PathCall::SetRegionUpdates { on: true, now });
    }

    /// Safe internal entry for `AreConnectedForUnit(unit, first, second)`.
    pub(crate) fn connected_for_unit_safe(unit: u64, (first, second): (u64, u64)) -> bool {
        let t = token();
        let u = unit_view(&t, unit);
        let q = Query::new(13);
        q.i(u.map_or(-1, |u| u.id() as i64));
        q.area(first);
        q.area(second);
        let flags = match u.and_then(|u| u.class().map(|c| (c, u.stats()))) {
            Some((c, s)) => crate::units::cls_answers::passable_flags(
                &c.unit_class().fields,
                s.as_ref().map(|s| &s.upgrade().fields),
            ),
            None => 0,
        };
        let result = are_connected(first, second, flags as i32);
        q.i(result as i64);
        result
    }

    /// `AreConnectedForUnit(unit, first, second)` with its CNTQ record (the unit's passable flags; 0 without one).
    ///
    /// # Safety
    /// `unit` 0 or a live unit; the continents live areas (or 0).
    pub fn connected_for_unit(unit: u64, first: u64, second: u64) -> bool {
        connected_for_unit_safe(unit, (first, second))
    }
}

#[cfg(not(test))]
pub use game::*;

/// `EEAIContinentManager::CanGetTo(unit, x, y)`.
///
/// # Safety
/// `unit` a live unit.
#[cfg(not(test))]
pub fn ee_astar_cm_can_get_to(unit: u64, x: i32, y: i32) -> bool {
    can_get_to_unit_safe(unit, (x, y))
}

#[cfg(test)]
#[path = "cm_unit_tests.rs"]
mod tests;
