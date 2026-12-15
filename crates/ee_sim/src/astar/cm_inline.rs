//! The continent manager's inline lookups the C++ header wrote out (ee/EEAIContinentManager.h: the tile and unit
//! overloads of GetContinentID, GetContinentAt, GetPathSector, GetPathSubSectorID, GetPathSubSectorAt, the area
//! lookups by a unit, CanGetToUnit) and the list fillers of its members that hand back vectors (the adjacent ids,
//! the choke points, the tiles next to an area): each member is now one call of these. A unit is its handle, read
//! through the world's views (its tile); none of these writes a capture record of its own (the CNTQ records are
//! the queries' they call, in the order the C++ called them).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_queries::{self, CmArea};
use crate::astar::continent_grid::EePoint;

/// A unit's tile (the C++ `ee_astar_unit_tile`).
fn unit_tile(unit: u64) -> (i32, i32) {
    let t = cm_queries::unit_tile(unit);
    (t.x as i32, t.y as i32)
}

impl EeAStarCmRecord {
    /// The continent of id `id` (`GetContinentAt`'s second half): 0 for id 0 or past the table.
    pub fn continent_of_id(&self, id: u16) -> u64 {
        if id == 0 {
            0
        } else {
            self.table_at(EeAStarCmTable::Continents, id as usize)
        }
    }

    /// The path sector at tile (x, y) (`GetPathSector(tile)`): 0 off the map.
    pub fn sector_at(&self, x: i32, y: i32) -> u64 {
        self.sector_index(x, y).map_or(0, |i| self.table_at(EeAStarCmTable::PathSectors, i))
    }

    /// The sub sector of id `id` (`GetPathSubSectorAt`'s second half): 0 for id 0.
    pub fn sub_sector_of_id(&self, id: u16) -> u64 {
        if id == 0 {
            0
        } else {
            self.table_at(EeAStarCmTable::PathSubSectors, id as usize)
        }
    }

    /// `GetContinentID(unit)`: the id at the unit's tile (0 off the grid).
    pub fn unit_continent_id(&self, unit: u64) -> u16 {
        let (x, y) = unit_tile(unit);
        self.continent_id_at(x, y)
    }

    /// `GetContinentAt(x, y)`: the continent at the tile (0 if none).
    pub fn continent_at(&self, x: i32, y: i32) -> u64 {
        self.continent_of_id(self.continent_id_at(x, y))
    }

    /// `GetContinentAt(unit)`: the continent at the unit's tile (0 off the grid or none).
    pub fn unit_continent_at(&self, unit: u64) -> u64 {
        let (x, y) = unit_tile(unit);
        self.continent_at(x, y)
    }

    /// `GetContinent(unit, kind)`: the region id of kind `kind` at the unit's tile (with its CNTQ record).
    pub fn unit_region_id(&self, unit: u64, kind: i32) -> u16 {
        let (x, y) = unit_tile(unit);
        self.region_id(x, y, kind)
    }

    /// The area lookups by a unit (`GetChokePointAt`, `GetForestAt`, `GetPathAreaAt` of a unit) at its tile.
    pub fn unit_area_at(&self, kind: CmArea, unit: u64) -> u64 {
        let (x, y) = unit_tile(unit);
        self.area_at(kind, x, y)
    }

    /// `GetPathSubSectorAt(x, y)`: the sub sector at the tile (0 if none).
    pub fn sub_sector_at(&self, x: i32, y: i32) -> u64 {
        self.sub_sector_of_id(self.sub_sector_id_at(x, y))
    }

    pub(crate) fn continent_id_at_in(&self, world: &crate::World, p: EePoint) -> u16 {
        if let Some(id) = self.grid_continent_id(p.x, p.y) {
            return id;
        }
        let Some(sector) =
            self.sector_index(p.x, p.y).map(|i| self.table_at(EeAStarCmTable::PathSectors, i)).filter(|&s| s != 0)
        else {
            return 0;
        };
        let Some(sector) = world.areas().sector(sector) else { return 0 };
        let h = sector
            .lists
            .neighbors
            .iter()
            .rev()
            .copied()
            .find(|&h| h != 0 && super::area_ops::area_contains_in(world, h, p))
            .unwrap_or_default();
        world.areas().continent(h).map_or(0, |c| c.rec.id)
    }

    pub(crate) fn continent_at_in(&self, world: &crate::World, p: EePoint) -> u64 {
        self.continent_of_id(self.continent_id_at_in(world, p))
    }

    pub(crate) fn sub_sector_id_at_in(&self, world: &crate::World, p: EePoint) -> u16 {
        if !((p.x as u32) < self.width && (p.y as u32) < self.height) {
            return 0;
        }
        if let Some(g) = self.sub_sector_ids.as_ref() {
            let at = self.width.wrapping_mul(p.x as u32).wrapping_add(p.y as u32) as usize;
            return g.get(at).copied().unwrap_or(0);
        }
        let Some(s) =
            self.sector_index(p.x, p.y).map(|i| self.table_at(EeAStarCmTable::PathSectors, i)).filter(|&s| s != 0)
        else {
            return 0;
        };
        let Some(sec) = world.areas().sector(s) else { return 0 };
        sec.lists
            .sub_sectors
            .iter()
            .find_map(|e| world.areas().sub_object(e.sub).filter(|o| o.tiles.set.contains(p)).map(|o| o.rec.id))
            .unwrap_or(0)
    }
}

/// `CanGetToUnit(unit, target)`: `CanGetTo(unit, the target's tile)`.
#[cfg(not(test))]
pub fn can_get_to_unit(unit: u64, target: u64) -> bool {
    let (x, y) = unit_tile(target);
    // SAFETY: live unit handle
    crate::astar::cm_unit::can_get_to_unit(unit, x, y)
}

/// `EEAIContinentManager::Clear(map)` of the registered manager: with the world's influence region size (0 without
/// the table; was EEAIContinentSave.cpp's).
///
/// # Safety
/// As [`cm_passes::clear`](crate::astar::cm_passes::clear).
#[cfg(not(test))]
pub fn clear_world(owner: &dyn crate::world::game_hooks::GameWorld, map: u64) {
    crate::astar::cm_passes::clear(owner, map);
}

/// `EEAIContinentManager::BuildRegions(map)` of the registered manager: the world's region size; the continent ids
/// are kept but in a small game (the map's `mL195610` under 0x4b, under 5 players and a population limit under
/// 1000).
///
/// # Safety
/// As [`cm_passes::build_regions`](crate::astar::cm_passes::build_regions); `map` is the live `EEMap*`.
#[cfg(not(test))]
pub fn build_regions_world(owner: &dyn crate::world::game_hooks::GameWorld, map: u64) {
    let (inputs, ids) = owner.inspect(crate::scenario::entry::region_inputs);
    crate::astar::cm_passes::build_regions(owner, map, &inputs, &ids);
}

use super::cm_passes::RegionOwner;
use crate::cp::herd::{AreaBounds, AreaHost, EeHerdPoint, EeHerdRect};

/// Sparse runs must outlive the borrow because the random stream's observer
/// can delete or change the source area on the first draw.
fn tile_set(world: &crate::World, area: u64) -> Option<ee_base::sparse::set::SparseArray> {
    let tiles = &super::objects::area_ref_in(world.areas(), world.towns(), area)?.tiles.set;
    (tiles.size() > 0).then(|| tiles.clone())
}

/// Snapshot the selected continent's sparse runs and random stream together so
/// draws happen after the world borrow ends.
pub(crate) struct ContinentSample {
    set: Option<ee_base::sparse::set::SparseArray>,
    random: std::sync::Arc<ee_base::random::RandomStream>,
}

impl ContinentSample {
    pub(crate) fn read(world: &crate::World, area: u64) -> Self {
        Self { set: tile_set(world, area), random: world.shared.random.clone() }
    }

    pub(crate) fn draw(self) -> EeHerdPoint {
        let point = area_random_point(self.set, || self.random.generate());
        EeHerdPoint::new(point.x, point.y)
    }
}

/// Sample a random point on `area` in `owner`, snapshotting the sparse tile set
/// before drawing so a random-stream observer can mutate or delete the area.
pub(crate) fn continent_point_in(owner: &dyn crate::world::game_hooks::GameWorld, area: u64) -> EeHerdPoint {
    RegionOwner(owner).inspect(|w| ContinentSample::read(w, area)).draw()
}

/// Select an exploration continent for `unit` in `owner` and draw a point from it,
/// preserving choice-before-snapshot draw order so an observer on the choice draw
/// runs before the chosen continent's tile set is snapshotted.
pub(crate) fn explore_continent_point_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
) -> Option<(i32, i32)> {
    const MOVEMENT_AIR: u8 = 1;
    const UNIT_TYPE_SP15_SPACE_FIGHTER: u64 = 0x2f6;
    enum Selection {
        Ready(ContinentSample),
        Choose(Vec<u64>, std::sync::Arc<ee_base::random::RandomStream>),
    }
    let session = RegionOwner(owner);
    let selection = session.inspect(|world| {
        let manager = super::world_view::RegisteredManager::in_world(world).record()?;
        let u = crate::world::UnitView::from_world_handle(world, unit);
        let class = u.as_ref().and_then(|u| u.class_in(world));
        let domains = class.as_ref().map_or(0, |c| c.domains());
        let blocked = domains & MOVEMENT_AIR != 0
            && super::world_view::published_map(world).is_some_and(|m| m.terrain.is_space_map())
            && !u.as_ref().zip(class.as_ref()).is_some_and(|(u, c)| {
                crate::units::cls_answers::can_move_on_terrain(
                    &c.unit_class().fields,
                    u.stats().map(|s| &s.upgrade().fields),
                    12,
                )
            });
        let ground = (domains & MOVEMENT_AIR == 0 || blocked)
            && class.as_ref().map_or(0, |c| c.unit_type()) != UNIT_TYPE_SP15_SPACE_FIGHTER;
        if ground {
            let (_, x, y) = cm_queries::unit_facts_in(world, unit);
            let area = manager.continent_at_in(world, EePoint { x, y });
            return (area != 0).then(|| Selection::Ready(ContinentSample::read(world, area)));
        }
        let mut candidates = Vec::new();
        for &c in manager.tables().tables[EeAStarCmTable::Continents as usize].iter().rev() {
            let Some(continent) = world.areas().continent(c) else {
                continue;
            };
            if continent.rec.category != super::cm_query::CATEGORY_MAP_EDGE {
                candidates.push(c);
            }
        }
        Some(Selection::Choose(candidates, world.shared.random.clone()))
    });
    let sample = match selection? {
        Selection::Ready(sample) => sample,
        Selection::Choose(candidates, random) => {
            if candidates.is_empty() {
                return None;
            }
            let limit = candidates.len() as i32;
            let k = ee_base::random::float_to_long(random.generate() * limit as f32).min(limit - 1);
            let area = candidates.get(k as usize).copied().unwrap_or(0);
            if area == 0 {
                return None;
            }
            session.inspect(|w| ContinentSample::read(w, area))
        }
    };
    let point = sample.draw();
    Some((point.mX, point.mY))
}

struct HullSample<'a> {
    session: RegionOwner<'a>,
    area: u64,
    random: &'a ee_base::random::RandomStream,
}
impl AreaBounds for HullSample<'_> {
    fn hull_bounds(&mut self) -> EeHerdRect {
        self.session.inspect(|w| {
            let b = super::objects::area_ref_in(w.areas(), w.towns(), self.area)
                .map(|a| a.area.hull_bounds)
                .unwrap_or_default();
            EeHerdRect { mBottom: b.bottom, mLeft: b.left, mRight: b.right, mTop: b.top }
        })
    }
    fn random_long(&mut self, min: i32, max: i32) -> i32 {
        self.random.generate_int(min, max)
    }
    fn map_tile(&mut self, x: i32, y: i32) -> bool {
        self.session.inspect(|w| w.map().and_then(|m| m.tile(i64::from(x), i64::from(y))).is_some())
    }
    fn hull_contains(&mut self, x: i32, y: i32) -> bool {
        self.session.inspect(|w| super::area_ops::hull_contains_in(w, self.area, super::hull::EeHullPoint::new(x, y)))
    }
}
impl AreaHost for HullSample<'_> {
    fn has_map(&mut self) -> bool {
        self.session.inspect(|w| w.map().is_some())
    }
    fn base_point(&mut self) -> EeHerdPoint {
        let set = self.session.inspect(|w| tile_set(w, self.area));
        let p = area_random_point(set, || self.random.generate());
        EeHerdPoint::new(p.x, p.y)
    }
}

/// Towns and herds use the same hull sampler. Only rectangles require a
/// second lookup after a draw to check the eligible map tiles.
pub fn sample_point(owner: &dyn crate::world::game_hooks::GameWorld, area: u64) -> EeHerdPoint {
    use super::objects::AreaKind;
    let session = RegionOwner(owner);
    let (random, kind, set) = session.inspect(|w| {
        let kind = w.areas().area_kind_of(area).or_else(|| w.towns().contains(area).then_some(AreaKind::Town));
        let set = match kind {
            Some(AreaKind::Herd | AreaKind::Town) => None,
            _ => tile_set(w, area),
        };
        (w.shared.random.clone(), kind, set)
    });
    if matches!(kind, Some(AreaKind::Herd | AreaKind::Town)) {
        return crate::cp::herd::random_area_point(&mut HullSample { session, area, random: &random });
    }
    let first = area_random_point(set, || random.generate());
    if kind == Some(AreaKind::Cm(crate::astar::cm::EeAStarCmTable::RectangleAreas)) {
        let tiles = session.inspect(|w| rect_candidates(w, area, first));
        if let Some(p) = rect_on_map_point(tiles, |min, max| random.generate_int(min, max)) {
            return EeHerdPoint::new(p.x, p.y);
        }
    }
    EeHerdPoint::new(first.x, first.y)
}

pub(super) fn area_random_point(
    set: Option<ee_base::sparse::set::SparseArray>,
    mut draw: impl FnMut() -> f32,
) -> crate::astar::hull::EeHullPoint {
    let point = set.map(|set| set.random_point(&mut draw)).unwrap_or_default();
    crate::astar::hull::EeHullPoint::new(point.x, point.y)
}

/// Resolve the map and area together. Only a failed first pick needs the
/// whole point list, in reverse BuildPointList order for the shuffle.
pub(super) fn rect_candidates(world: &crate::World, area: u64, first: crate::astar::hull::EeHullPoint) -> Vec<EePoint> {
    let mut points = Vec::new();
    let Some(map) = world.map() else { return points };
    if map.tile(i64::from(first.x), i64::from(first.y)).is_some() {
        return points;
    }
    if let Some(record) = crate::astar::objects::area_ref_in(world.areas(), world.towns(), area) {
        record.tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
        points.retain(|p| map.tile(i64::from(p.x), i64::from(p.y)).is_some());
        points.reverse();
    }
    points
}

/// Shuffle eligible tiles only after releasing the map borrow.
pub(super) fn rect_on_map_point(mut tiles: Vec<EePoint>, random: impl FnMut(i32, i32) -> i32) -> Option<EePoint> {
    crate::units::uu_direct::ai_random_shuffle(&mut tiles, random);
    tiles.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> EeAStarCmRecord {
        EeAStarCmRecord::new()
    }

    #[test]
    fn the_rectangles_point_is_a_shuffled_on_map_tile() {
        let p = |x, y| EePoint { x, y };
        let mut world = crate::World::new();
        let mut map = Box::new(crate::world::Map::new(1.0));
        map.rts.mSize = 5;
        map.rts.mU19561C = 5;
        map.reserve_tiles(25);
        map.reset_grid(25);
        for x in [1, 2, 4] {
            let (idx, _) = map.take_next_tile(0.0).unwrap();
            map.set_grid_slot(x, 1, Some(idx));
        }
        world.install_map(map);
        let (_, h) = world.towns_mut().alloc_town(0);
        world.towns_mut().get_mut(h).unwrap().area.tiles.set.create(&[p(1, 1), p(2, 1), p(3, 1), p(4, 1)]);
        let candidates = rect_candidates(&world, h, crate::astar::hull::EeHullPoint::new(3, 1));
        assert_eq!(candidates, [p(1, 1), p(2, 1), p(4, 1)]);
        // the on-map tiles from the back: (1,1), (2,1), (4,1); draws (0, 1) -> 0, (0, 2) -> 2
        let mut draws = vec![];
        let got = rect_on_map_point(candidates, |a, b| {
            draws.push((a, b));
            if b == 2 {
                2
            } else {
                0
            }
        });
        assert_eq!(draws, vec![(0, 1), (0, 2)]);
        // [(1,1),(2,1),(4,1)] -> swap(1,0) -> [(2,1),(1,1),(4,1)] -> swap(2,2) -> first (2,1)
        assert_eq!(got, Some(p(2, 1)));
        let first = crate::astar::hull::EeHullPoint::new(1, 1);
        let none = rect_candidates(&world, h, first);
        assert_eq!(rect_on_map_point(none, |_, _| panic!("no shuffle on a valid first tile")), None);
    }

    #[test]
    fn specialized_areas_can_draw_from_their_base_without_recursion() {
        use crate::astar::objects;
        let town = objects::new_town_storage(0);
        let herd = objects::new_herd(9);
        for h in [town, herd] {
            objects::with_area(h, |_, tiles| tiles.set.create(&[EePoint { x: 6, y: 11 }]));
            let picked = sample_point(&crate::astar::cm_passes::Fixture, h);
            assert_eq!((picked.mX, picked.mY), (6, 11));
        }
        objects::delete_town_storage(town);
        objects::delete_herd_storage(herd);
    }

    #[test]
    fn random_draw_can_reenter_and_free_the_source_area() {
        let h = crate::astar::objects::new_object(EeAStarCmTable::RectangleAreas);
        crate::astar::objects::with_area(h, |_, tiles| tiles.set.create(&[EePoint { x: 2, y: 7 }]));
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        let owner = crate::astar::cm_passes::Fixture;
        let random = RegionOwner(&owner).inspect(|w| w.shared.random.clone());
        let draws = Arc::new(AtomicUsize::new(0));
        let observed = draws.clone();
        random.set_trace(Some(Arc::new(move |_, _| {
            if observed.fetch_add(1, Ordering::Relaxed) == 0 {
                crate::astar::objects::free_object(h);
            }
        })));
        let picked = sample_point(&owner, h);
        assert_eq!((picked.mX, picked.mY), (2, 7));
        let before = draws.load(Ordering::Relaxed);
        assert!(before > 0);
        let missing = sample_point(&owner, h);
        random.set_trace(None);
        assert_eq!((missing.mX, missing.mY), (0, 0));
        assert_eq!(draws.load(Ordering::Relaxed), before);
    }

    #[test]
    fn lookups_of_an_empty_manager_are_none() {
        let r = record();
        assert_eq!(r.continent_id_at(3, 4), 0);
        assert_eq!(r.continent_at(-1, 4), 0);
        assert_eq!(r.sector_at(0, 0), 0);
        assert_eq!(r.sub_sector_id_at(0, 0), 0);
        assert_eq!(r.sub_sector_at(0, 0), 0);
    }

    #[test]
    fn ids_of_a_table_entry() {
        let mut r = record();
        r.tables_mut().tables[EeAStarCmTable::Continents as usize].resize(3, 0);
        r.tables_mut().tables[EeAStarCmTable::Continents as usize][2] = 0x50;
        assert_eq!(r.continent_of_id(2), 0x50);
        assert_eq!(r.continent_of_id(0), 0);
        assert_eq!(r.continent_of_id(7), 0);
        assert_eq!(r.sub_sector_of_id(0), 0);
    }

    #[test]
    fn continent_point_and_explore_choice_isolate_worlds_and_preserve_observer_draw_order() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Mutex,
        };
        struct Owner(Mutex<crate::World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("no outstanding world borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("no outstanding world borrow"));
            }
        }
        const H1: u64 = 0xc101;
        const H2: u64 = 0xc102;
        let make_continent = |id: u16, tile: EePoint| {
            let mut obj = Box::<crate::astar::objects::EeAStarContinentObj>::default();
            obj.rec.id = id;
            obj.rec.category = 1;
            obj.base.tiles.set.create(&[tile]);
            obj
        };
        let setup = |seed: u32, t1: EePoint, t2: EePoint| {
            let cell = Arc::new(Owner(Mutex::new(crate::World::new())));
            let owner: &dyn crate::world::game_hooks::GameWorld = cell.as_ref();
            let unit = owner.update(|w| {
                w.shared.random.set_seed(seed);
                let a = w.areas_mut().insert_continent_for_test(H1, make_continent(1, t1));
                let b = w.areas_mut().insert_continent_for_test(H2, make_continent(2, t2));
                assert_eq!((a.index(), b.index()), (0, 1));
                crate::astar::world_view::install_manager(w, |mut rec| {
                    rec.width = 16;
                    rec.height = 16;
                    rec.tables_mut().tables[EeAStarCmTable::Continents as usize] = vec![0, H1, H2];
                    Box::into_raw(Box::new(rec))
                });
                let cid = crate::ids::ClassId::new(0);
                let mut cls = crate::world::UnitClass::new();
                cls.fields.mDomains = 1;
                cls.fields.mUnitType = 0x2f6;
                w.unit_classes_mut().insert(cid, cls);
                let mut u = Box::new(crate::world::Unit::new(true));
                u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                u.unit.mUnitClass = Some(cid);
                w.units_mut().insert(u, true).1
            });
            (cell, unit)
        };
        let (first_cell, first_air) = setup(77, EePoint { x: 3, y: 9 }, EePoint { x: 14, y: 15 });
        let (second_cell, second_air) = setup(901, EePoint { x: 41, y: 42 }, EePoint { x: 88, y: 89 });
        let first: &dyn crate::world::game_hooks::GameWorld = first_cell.as_ref();
        let second: &dyn crate::world::game_hooks::GameWorld = second_cell.as_ref();
        let second_seed_before = second.inspect(|w| w.shared.random.seed());

        // Observer on first draw deletes H1 in `first`; `ContinentSample` already snapshotted its tiles.
        let first_rng = first.inspect(|w| w.shared.random.clone());
        let draws = Arc::new(AtomicUsize::new(0));
        let trace_cell = first_cell.clone();
        let trace_draws = draws.clone();
        first_rng.set_trace(Some(Arc::new(move |_, _| {
            if trace_draws.fetch_add(1, Ordering::Relaxed) == 0 {
                let owner: &dyn crate::world::game_hooks::GameWorld = trace_cell.as_ref();
                owner.update(|w| assert!(w.areas_mut().free_by_handle(H1)));
            }
        })));
        let picked_first = continent_point_in(first, H1);
        assert_eq!((picked_first.mX, picked_first.mY), (3, 9));
        let draw_count = draws.load(Ordering::Relaxed);
        assert!(draw_count > 0);
        let gone = continent_point_in(first, H1);
        first_rng.set_trace(None);
        assert_eq!((gone.mX, gone.mY), (0, 0));
        assert_eq!(draws.load(Ordering::Relaxed), draw_count);

        // `second` uses the exact same continent handle H1 and keeps its own tiles and RNG state.
        assert_eq!(second.inspect(|w| w.shared.random.seed()), second_seed_before);
        let picked_second = continent_point_in(second, H1);
        assert_eq!((picked_second.mX, picked_second.mY), (41, 42));

        // Restore H1 in `first` and verify exact random draw order against a reference stream.
        first.update(|w| {
            w.shared.random.set_seed(77);
            w.areas_mut().insert_continent_for_test(H1, make_continent(1, EePoint { x: 5, y: 6 }));
        });
        let ref_rng = ee_base::random::RandomStream::default();
        ref_rng.set_seed(77);
        let candidates = [H2, H1];
        let k = ee_base::random::float_to_long(ref_rng.generate() * 2.0).min(1) as usize;
        let expected_set = first.inspect(|w| tile_set(w, candidates[k])).unwrap();
        let expected_pt = expected_set.random_point(&mut || ref_rng.generate());
        assert_eq!(explore_continent_point_in(first, first_air), Some((expected_pt.x, expected_pt.y)));
        assert_eq!(first.inspect(|w| w.shared.random.seed()), ref_rng.seed());

        // Observer on draw #0 (the continent choice draw) mutates both continents BEFORE the tile snapshot.
        let choice_draws = Arc::new(AtomicUsize::new(0));
        let trace_cell = first_cell.clone();
        let observed = choice_draws.clone();
        first_rng.set_trace(Some(Arc::new(move |_, _| {
            if observed.fetch_add(1, Ordering::Relaxed) == 0 {
                let owner: &dyn crate::world::game_hooks::GameWorld = trace_cell.as_ref();
                owner.update(|w| {
                    for h in [H1, H2] {
                        w.areas_mut().continent_mut(h).unwrap().base.tiles.set.create(&[EePoint { x: 71, y: 72 }]);
                    }
                });
            }
        })));
        assert_eq!(explore_continent_point_in(first, first_air), Some((71, 72)));
        first_rng.set_trace(None);
        let second_explore = explore_continent_point_in(second, second_air);
        assert!(matches!(second_explore, Some((41, 42) | (88, 89))));
    }
}
