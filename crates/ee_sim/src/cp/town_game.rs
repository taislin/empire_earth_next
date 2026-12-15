//! The town's game host (Rust's whole: town_world.rs; the area's draws herd_world.rs `area_draw`) and the entry
//! points `EETown`'s members forward to. Absent from a test binary.

#![cfg(not(test))]

use super::town::{EeTownFields, EeTownUnit, Point, Town, TownHost};
use super::town_world;
use crate::astar::{continent_grid::EePoint, hull::EeHullPoint, objects};

use crate::astar::objects::AreaEdit;
use crate::astar::world_view::RegisteredManager;
use crate::world::game_hooks::GameWorld;

struct Game<'a> {
    owner: &'a dyn GameWorld,
    transition: (bool, bool),
    town: u64,
}

impl Game<'_> {
    fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        self.owner.inspect(f)
    }

    fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        self.owner.update(f)
    }

    fn with_manager<R>(&self, f: impl FnOnce(&crate::World, RegisteredManager) -> R) -> R {
        self.inspect(|world| f(world, RegisteredManager::in_world(world)))
    }
}

impl TownHost for Game<'_> {
    fn unit(&self, unit: u64) -> EeTownUnit {
        town_world::unit_in(self.owner, unit).unwrap_or_default()
    }
    fn is_town_unit(&self, unit: u64) -> bool {
        town_world::is_town_unit_in(self.owner, unit)
    }
    fn has_tiles(&self) -> bool {
        self.inspect(|w| objects::area_ref_in(w.areas(), w.towns(), self.town).is_some_and(|a| a.tiles.set.size() != 0))
    }
    fn hull_contains(&self, (x, y): Point) -> bool {
        self.inspect(|w| crate::astar::area_ops::hull_contains_in(w, self.town, EeHullPoint::new(x, y)))
    }
    fn hull_points(&self) -> Vec<Point> {
        self.inspect(|w| {
            objects::area_ref_in(w.areas(), w.towns(), self.town)
                .map(|rec| rec.area.hull_points().iter().map(|p| (p.x, p.y)).collect())
                .unwrap_or_default()
        })
    }
    fn insert_tile(&mut self, (x, y): Point) {
        self.update(|w| {
            objects::with_area_in(w, self.town, |_, tiles| tiles.set.insert(EePoint { x, y }));
        });
    }
    fn contains_tile(&self, (x, y): Point) -> bool {
        self.inspect(|w| {
            objects::area_ref_in(w.areas(), w.towns(), self.town)
                .is_some_and(|a| a.tiles.set.contains(EePoint { x, y }))
        })
    }
    fn remove_tile(&mut self, (x, y): Point) {
        self.update(|w| {
            objects::with_area_in(w, self.town, |_, tiles| tiles.set.remove(EePoint { x, y }));
        });
    }
    fn tiles(&self, other: Option<u64>) -> Vec<Point> {
        let target = other.filter(|&h| h != 0).unwrap_or(self.town);
        let mut points = Vec::new();
        self.inspect(|w| {
            if let Some(area) = objects::area_ref_in(w.areas(), w.towns(), target) {
                area.tiles.set.points(ee_base::sparse::set::PointList::All(1), &mut points);
            }
        });
        points.into_iter().map(|p| (p.x, p.y)).collect()
    }
    fn create(&mut self, points: &[Point]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| EePoint { x, y }).collect();
        self.update(|w| crate::astar::cm_host::area_create_in(w, self.town, &points));
    }
    fn set_hull(&mut self, points: &[Point]) {
        let points: Vec<_> = points.iter().map(|&(x, y)| EeHullPoint::new(x, y)).collect();
        self.update(|w| objects::set_hull_in(w, self.town, &points));
    }
    fn clear_hull(&mut self) {
        self.update(|w| {
            objects::with_area_in(w, self.town, |rec, _| rec.clear_hull());
        });
    }
    fn closest_hull(&self, (x, y): Point) -> Point {
        let q = self
            .inspect(|w| crate::astar::area_ops::closest_in(w, self.town, EeHullPoint::new(x, y)))
            .unwrap_or_default();
        (q.x, q.y)
    }
    fn continent_at(&self, (x, y): Point) -> u16 {
        self.with_manager(|w, manager| manager.record().map_or(0, |r| r.continent_id_at_in(w, EePoint { x, y })))
    }
    fn connected(&self, id: u16) -> Vec<u16> {
        self.with_manager(|_, manager| {
            manager.record().map(|r| crate::astar::cm_queries::adjacent_ids(r, id, true)).unwrap_or_default()
        })
    }
    fn category(&self, id: u16) -> i64 {
        self.with_manager(|w, manager| {
            let Some(c) = manager
                .record()
                .and_then(|r| {
                    r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(id as usize).copied()
                })
                .filter(|&h| h != 0)
            else {
                return -1;
            };
            w.areas().continent(c).map_or(0, |o| i64::from(o.rec.category))
        })
    }
    fn closest_points(&mut self, id: u16) -> Option<(Point, Point)> {
        let mut measurements = crate::astar::area_continent::Measurements::default();
        let result = self.with_manager(|world, manager| {
            let c = manager.record()?.table_at(crate::astar::cm::EeAStarCmTable::Continents, id as usize);
            if c == 0 {
                return None;
            }
            let (found, (a, b)) = measurements.closest_points(world, c, self.town);
            found.then_some(((a.x, a.y), (b.x, b.y)))
        });
        measurements.commit();
        result
    }
    fn find_patrol(&mut self, f: &mut EeTownFields) {
        town_world::find_patrol(self.town, f)
    }
    fn new_patrol(&mut self, f: &mut EeTownFields) {
        town_world::new_patrol_in(self.owner, f)
    }
    fn set_patrol(&mut self, f: &EeTownFields, points: &[Point]) {
        town_world::set_patrol(f, points)
    }
    fn drop_patrol(&mut self, f: &mut EeTownFields) {
        town_world::drop_patrol(f)
    }
    fn flags(&self) -> (bool, bool) {
        self.transition
    }
}

fn edit_town_in<'a, R>(
    owner: &'a dyn GameWorld,
    edit: AreaEdit<EeTownFields>,
    body: impl FnOnce(&mut Town<'_, Game<'a>>) -> R,
) -> (u64, R) {
    edit.run_in(owner, |town, fields, runtime| {
        let mut game = Game { owner, town, transition: runtime.transition };
        (town, body(&mut Town::new(&mut game, fields)))
    })
}

fn with_town_in<'a, R>(owner: &'a dyn GameWorld, town: u64, body: impl FnOnce(&mut Town<'_, Game<'a>>) -> R) -> R {
    edit_town_in(owner, AreaEdit::Update(town), body).1
}

/// `EETown::AddUnit`.
pub fn add_unit_in(owner: &dyn GameWorld, town: u64, unit: u64) -> bool {
    with_town_in(owner, town, |t| t.add_unit(unit))
}

/// `EETown::RemoveUnit`.
pub fn remove_unit_in(owner: &dyn GameWorld, town: u64, unit: u64) -> bool {
    with_town_in(owner, town, |t| t.remove_unit(unit))
}

/// `EETown::CanTake`.
pub fn can_take_in(owner: &dyn GameWorld, town: u64, unit: u64) -> bool {
    with_town_in(owner, town, |t| t.can_take(unit))
}

/// `EETown::Merge` snapshots both towns in `owner` before entering the simulation.
pub fn merge_in(owner: &dyn GameWorld, town: u64, other: u64) {
    AreaEdit::<EeTownFields>::Update(town).run_with_in(
        owner,
        |world| world.towns().get(other).map(|obj| obj.town),
        |_, fields, runtime, source| {
            if let Some(source) = source {
                let mut game = Game { owner, town, transition: runtime.transition };
                Town::new(&mut game, fields).merge(other, &source);
            }
        },
    );
}

/// `EETown::UpdateNearWater`.
pub fn update_near_water_in(owner: &dyn GameWorld, town: u64) -> bool {
    with_town_in(owner, town, |t| t.update_near_water())
}

/// `EETown::RefreshPatrolGroup`.
pub fn refresh_patrol_group_in(owner: &dyn GameWorld, town: u64) {
    with_town_in(owner, town, |t| t.refresh_patrol_group())
}

/// `new EETown(player, id)` in `owner`.
pub fn new_town_in(owner: &dyn GameWorld, player: u64, id: i32) -> u64 {
    edit_town_in(owner, AreaEdit::Create(player), |t| {
        t.set_town_id(id);
        t.reset();
    })
    .0
}

/// `delete` of a town in `owner` (0: nothing).
pub fn delete_town_in(owner: &dyn GameWorld, h: u64) {
    if h == 0 {
        return;
    }
    edit_town_in(owner, AreaEdit::Delete(h), |t| t.reset());
}
