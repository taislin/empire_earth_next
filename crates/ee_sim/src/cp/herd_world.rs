//! Live area queries and herd actions. Unit reads return owned facts so goals,
//! formations and births can reenter the simulation after the borrow ends.

// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

/// cbindgen:ignore
#[cfg_attr(test, allow(dead_code))]
mod k {
    pub(super) const MOVEMENT_SEA: u8 = 4;
    pub(super) const TYPE_FISHING_BOAT_STONE: u32 = 0x6c;
    pub(super) const TYPE_FISHING_BOAT_BRONZE: u32 = 0x6d;
    pub(super) const TYPE_FISHING_BOAT_MODERN: u32 = 0xd3;
    pub(super) const CATEGORY_SUBMERGED_NAVAL: u32 = 0xa;
    pub(super) const CATEGORY_SEA_ANIMAL: u32 = 0x1b;
    pub(super) const ACTION_INITIAL_ATTACK_STATE: i64 = 2016;
    pub(super) const ACTION_PREPARE_TO_MOVE: i64 = 8000;
}
use k::*;

/// What the herd's unit filter reads of a unit.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FilterUnit {
    pub on_map: bool,
    pub domains: u8,
    pub unit_type: u32,
    pub category: u32,
    pub player_id: u32,
    pub hit_points: i32,
}

/// The filter of Chase/GetPrey (`EEHerdUnitFilter`): a living sea-going unit on the map, on `continent` (0: any),
/// either a fishing boat (`huntable`) or a non-gaia unit that is no submarine or sea animal, moving when `moving`
/// (more than one waypoint). `unit_continent` and `waypoints` are asked only where the original's `&&` asked them.
pub(crate) fn herd_filter(
    huntable: bool,
    moving: bool,
    continent: u16,
    u: &FilterUnit,
    unit_continent: impl FnOnce() -> u16,
    waypoints: impl FnOnce() -> i64,
) -> bool {
    if u.domains & MOVEMENT_SEA == 0 || !u.on_map {
        return false;
    }
    let kind = if huntable {
        u.unit_type >= TYPE_FISHING_BOAT_STONE
            && (u.unit_type <= TYPE_FISHING_BOAT_BRONZE || u.unit_type == TYPE_FISHING_BOAT_MODERN)
    } else {
        u.category != CATEGORY_SUBMERGED_NAVAL && u.category != CATEGORY_SEA_ANIMAL && u.player_id != 0
    };
    kind && (continent == 0 || unit_continent() == continent) && (!moving || waypoints() > 1) && u.hit_points > 0
}

use super::{Change, Selection};
use crate::astar::area_continent::Measurements;

/// Saved herd IDs can resolve to shadowed units during reload. Missing IDs
/// keep their place, including when a prey list is read after releasing a target.
struct SavedMember(u32);

impl Selection for SavedMember {
    type Matched<'w> = u64;

    fn select_in(self, w: &crate::World) -> Option<u64> {
        crate::units::ffi::resolve_unit_in(w, self.0).map(|unit| unit.as_handle())
    }
}

struct HerdMembers<'a>(&'a [u32]);

impl Selection for HerdMembers<'_> {
    type Matched<'w> = Vec<u64>;

    fn select_in(self, w: &crate::World) -> Option<Vec<u64>> {
        Some(self.0.iter().map(|&id| SavedMember(id).select_in(w).unwrap_or(0)).collect())
    }
}

/// Select only after release_target, measuring the surviving candidates
/// and resolving the winner's roster from a single world generation.
struct NearestPrey<'a> {
    hunter: u64,
    herds: &'a [u64],
}

impl Selection for NearestPrey<'_> {
    type Matched<'w> = (Vec<u64>, Measurements);

    fn select_in(self, w: &crate::World) -> Option<Self::Matched<'_>> {
        let mut measurements = Measurements::default();
        let herd = super::herd::nearest_herd(self.herds, |h| measurements.hull_distance_squared(w, h, self.hunter));
        let prey = if herd == 0 {
            Vec::new()
        } else {
            let ids = &w.areas().herd_fields(herd).expect("live herd fields").mLists.units;
            HerdMembers(ids).select_in(w)?
        };
        Some((prey, measurements))
    }
}

/// Capture tile occupants in traversal order. The caller runs IsPassableBy after
/// this borrow ends, before considering whether the corresponding owner blocks us.
fn stand_nodes(
    w: &crate::World,
    mover: &crate::world::Unit,
    pos: crate::ids::TilePos,
    members: &[u32],
) -> Option<Vec<(u64, bool)>> {
    let tile = w.map()?.tile_at_pos(pos)?;
    let units = w.units();
    let handle = mover.as_handle();
    let class = w.class(mover.unit.mUnitClass?)?;
    let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(mover.unit.mStats));
    if !crate::units::cls_answers::can_move_on_terrain(&class.fields, stats.map(|s| &s.fields), tile.terrain_type()) {
        return None;
    }
    let holder = units.handle_of_opt(mover.complex.mHolder);
    let members = HerdMembers(members).select_in(w)?;
    Some(
        tile.units()
            .iter()
            .map(|&node| {
                let Some(unit) = units.get_by_handle(node) else { return (0, false) };
                let owner = unit.unit.mComplexUnit.and_then(|id| units.get(id));
                let blocked = owner.is_some_and(|o| {
                    holder != o.as_handle()
                        && members.contains(&o.as_handle())
                        && units.handle_of_opt(o.complex.mHolder) != handle
                });
                (node, blocked)
            })
            .collect(),
    )
}

/// Resolve all linked records through the same owner, including model and waypoints.
fn unit_record(w: &crate::World, u: crate::world::UnitView<'_>, r: &mut super::herd::EeHerdUnit) {
    let c = u.complex_fields();
    let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit_fields().mStats));
    r.unit_id = u.id();
    r.handle = r.unit_id;
    r.tile_x = u.rts_fields().mTileX;
    r.tile_y = u.rts_fields().mTileY;
    r.hit_points = u.unit_fields().mHitPoints;
    r.growth = c.mGrowth;
    r.graze_time = c.mGrazeTime;
    r.grow_time = c.mGrowTime;
    r.command = u.command_type() as i32;
    r.waypoints = u.waypoint_count() as i64;
    r.held = c.mHeldUnits.len() as i64;
    r.holder = w.units().handle_of_opt(c.mHolder);
    r.herd = u.herd_handle();
    r.herd_animal = w.areas().herd_fields(r.herd).map(|h| h.mAnimal);
    r.player = u.player_in(w).map_or(0, |p| p.handle());
    r.last_attacker = w.units().handle_of_opt(c.mLastAttacker);
    r.model = stats.map_or(0, |s| s.model_handle());
    if let Some(k) = u.class_in(w) {
        let f = &k.unit_class().fields;
        r.attack = f.mAttack;
        r.ammo_type = f.mAmmoType;
        r.animal_id = f.mAnimalID;
    }
    r.disabled = c.mIsDisabled;
    r.initialized = stats.is_some_and(|s| s.fields.mIsInitialized);
    r.has_goal = c.mGoalState.is_some();
    r.regrowing = c.mIsRegrowing;
    r.b34f = c.mB34F;
}

/// A reference callback may replace the unit or its stats. Bind the herd and
/// read the current timers and initialization flag after that callback.
struct JoinHerd {
    unit: u64,
    herd: u64,
}

impl Change for JoinHerd {
    type Output = (bool, u32);

    fn apply_in(self, w: &mut crate::World) -> Self::Output {
        let Some(unit) = w.units_mut().get_by_handle_mut(self.unit) else { return (false, 0) };
        unit.complex.mHerd = crate::ids::HerdHandle::from_u64(self.herd);
        let graze_time = unit.complex.mGrazeTime;
        let stats = crate::ids::StatsHandle::opt_u64(unit.unit.mStats);
        (w.upgrade(stats).is_some_and(|s| s.fields.mIsInitialized), graze_time)
    }
}

struct Circle {
    handle: u64,
    retain: bool,
    members: Vec<u64>,
}

/// Move orders carry their radius. Other orders must yield for a physics
/// draw after publishing the initial centre but before calculating slots.
enum CirclePlacement<'a> {
    Start(super::herd::Formation, &'a [u32]),
    Resume(Circle, f32),
}

impl Change for CirclePlacement<'_> {
    type Output = std::ops::ControlFlow<(Vec<u64>, Vec<super::herd::Slot>), Circle>;

    fn apply_in(self, w: &mut crate::World) -> Self::Output {
        use super::herd::Formation;
        use crate::formations::units as formations;
        use ee_base::math::types::Ge3DPoint;
        use std::ops::ControlFlow::{Break, Continue};
        let (circle, radius) = match self {
            Self::Start(plan, ids) => {
                let members = || HerdMembers(ids).select_in(w).expect("herd roster");
                let position = |target| {
                    w.units().get_by_handle(target).map_or([0.0; 3], |u| {
                        let m = &u.physical_model.location.m;
                        [m[0][3], m[1][3], m[2][3]]
                    })
                };
                let (units, center) = match plan {
                    Formation::MoveTo { place: false, .. } => {
                        // Even skipped moves consume a formation ID.
                        let handle = formations::formation_new_in(w, 6);
                        formations::formation_dereference_in(w, handle);
                        return Break((Vec::new(), Vec::new()));
                    }
                    Formation::MoveTo { center, .. } => (members(), [center.x, center.y, center.z]),
                    Formation::Chase { target_id } => {
                        let units = members();
                        let target = SavedMember(target_id).select_in(w).unwrap_or(0);
                        (units, position(target))
                    }
                    Formation::Surround { target } => {
                        let center = position(target);
                        (members(), center)
                    }
                };
                let handle = formations::formation_new_in(w, 6);
                formations::formation_fields_mut_in(w, handle).mCenter = center;
                let circle = Circle { handle, retain: matches!(plan, Formation::Chase { .. }), members: units };
                match plan {
                    Formation::MoveTo { radius, .. } => (circle, radius),
                    _ => return Continue(circle),
                }
            }
            Self::Resume(circle, radius) => (circle, radius),
        };
        formations::formation_fields_mut_in(w, circle.handle).mMinRadius = radius;
        let slots = formations::formation_place_in(w, circle.handle, &circle.members);
        if !circle.retain {
            formations::formation_dereference_in(w, circle.handle);
        }
        let slots = slots
            .into_iter()
            .map(|s| {
                let [x, y, z] = s.position;
                super::herd::Slot { position: Ge3DPoint { x, y, z }, heading: s.heading }
            })
            .collect();
        Break((circle.members, slots))
    }
}

#[cfg(not(test))]
pub(crate) use game::*;

#[cfg(not(test))]
pub mod game {

    use super::super::{herd::*, EditUnit, Owner, UnitKey};
    use super::*;
    use crate::astar::continent_grid::EePoint;
    use crate::astar::hull::EeHullPoint;
    use crate::astar::objects;
    use ee_base::math::types::Ge3DPoint;

    pub(crate) trait HerdAccess {
        fn inspect_world<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R;
        fn update_world<R>(&self, edit: impl FnOnce(&mut crate::World) -> R) -> R;
        fn select<S: Selection, R>(
            &self,
            selection: S,
            read: impl for<'w> FnOnce(&'w crate::World, S::Matched<'w>) -> R,
        ) -> Option<R>;
        fn change<C: Change>(&self, edit: C) -> C::Output;
        fn unit_by_id(&self, id: u32) -> u64;
        fn hull_contains(&self, herd: u64, point: EeHullPoint) -> bool;
        fn closest_hull(&self, herd: u64, point: EeHullPoint) -> Option<EeHullPoint>;
        fn active_map<R>(&self, read: impl FnOnce(&crate::world::Map) -> R) -> Option<R>;
        fn map_size(&self) -> MapSize;
    }

    impl HerdAccess for &dyn crate::world::game_hooks::GameWorld {
        fn inspect_world<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R {
            self.inspect(read)
        }
        fn update_world<R>(&self, edit: impl FnOnce(&mut crate::World) -> R) -> R {
            self.update(edit)
        }
        fn select<S: Selection, R>(
            &self,
            selection: S,
            read: impl for<'w> FnOnce(&'w crate::World, S::Matched<'w>) -> R,
        ) -> Option<R> {
            self.inspect(|world| selection.select_in(world).map(|matched| read(world, matched)))
        }
        fn change<C: Change>(&self, edit: C) -> C::Output {
            self.update(|world| edit.apply_in(world))
        }
        fn unit_by_id(&self, id: u32) -> u64 {
            self.inspect(|world| crate::units::player_units::UnitQuery::WorldComplex(id).resolve(world))
                .unwrap_or_default()
        }
        fn hull_contains(&self, herd: u64, point: EeHullPoint) -> bool {
            self.inspect(|world| crate::astar::area_ops::hull_contains_in(world, herd, point))
        }
        fn closest_hull(&self, herd: u64, point: EeHullPoint) -> Option<EeHullPoint> {
            self.inspect(|world| crate::astar::area_ops::closest_in(world, herd, point))
        }
        fn active_map<R>(&self, read: impl FnOnce(&crate::world::Map) -> R) -> Option<R> {
            self.inspect(|world| world.map().map(read))
        }
        fn map_size(&self) -> MapSize {
            self.inspect(|world| {
                let (width, height) = crate::astar::world_view::RegisteredManager::in_world(world)
                    .record()
                    .map_or((0, 0), |r| (r.width, r.height));
                let side = world.map().map_or(0, |m| m.size() as i32);
                MapSize { width, height, side }
            })
        }
    }

    /// `kUnitFamilyAnimal`, `kUnitFamilyFish`
    const FAMILY_ANIMAL: u32 = 0x11;
    const FAMILY_FISH: u32 = 0x12;

    fn animal_on_map_facts(w: &crate::World, u: &crate::world::Unit) -> Option<(i32, i32, u32, i32)> {
        let cls = w.class(u.unit.mUnitClass?)?;
        Some((u.rts.mTileX, u.rts.mTileY, cls.fields.mFamily, cls.fields.mUnitType as i32))
    }

    fn is_placed_animal(facts: Option<(i32, i32, u32, i32)>) -> bool {
        let Some((tile_x, tile_y, family, unit_type)) = facts else {
            return false;
        };
        (family == FAMILY_ANIMAL || family == FAMILY_FISH)
            && ee_data::db_tables::find_animal_id(unit_type).is_some()
            && tile_x != -10000
            && tile_y != -10000
    }

    /// Whether unit `unit` (an `EEUnit*`) is a placed animal or fish of a known animal type in `owner`.
    pub fn is_animal_on_map_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> bool {
        is_placed_animal(
            owner.inspect(|w| {
                UnitKey::Handle(unit).select_in(w).and_then(|id| animal_on_map_facts(w, w.units().get(id)?))
            }),
        )
    }

    pub(crate) struct Game<T> {
        pub(crate) tick: T,
        pub(crate) assets: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
        pub(crate) herd: u64,
        pub(crate) runtime: objects::AreaRuntime,
    }

    impl<T: HerdAccess> Game<T> {
        fn bounds(&self, area: u64) -> EeHerdRect {
            let b = self.tick.inspect_world(|w| {
                objects::area_ref_in(w.areas(), w.towns(), area).map(|a| a.area.hull_bounds).unwrap_or_default()
            });
            EeHerdRect { mBottom: b.bottom as i32, mLeft: b.left as i32, mRight: b.right as i32, mTop: b.top as i32 }
        }
        // Return the map handle only for an existing tile. Terrain callbacks run
        // after the borrow ends.
        fn map_at(&self, x: i32, y: i32) -> Option<u64> {
            self.tick.active_map(|map| map.tile(i64::from(x), i64::from(y)).map(|_| map.as_handle())).flatten()
        }

        fn read_unit<R>(
            &self,
            key: impl Into<UnitKey>,
            read: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R,
        ) -> Option<R> {
            self.tick.select(key.into(), |w, id| Some(read(w, crate::world::UnitView::from_world_id(w, id)?))).flatten()
        }

        fn with_unit<R>(&self, handle: u64, read: impl FnOnce(&crate::World, &crate::world::Unit) -> R) -> Option<R> {
            self.tick.select(UnitKey::Handle(handle), |w, id| Some(read(w, w.units().get(id)?))).flatten()
        }

        fn detach_unit(
            &self,
            handle: u64,
            change: impl FnOnce(&mut crate::world::Unit) -> Option<crate::ids::UnitId>,
        ) -> u64 {
            self.tick.change(EditUnit(UnitKey::Handle(handle), change))
        }

        fn edit_unit(&self, handle: u64, change: impl FnOnce(&mut crate::world::Unit)) {
            self.detach_unit(handle, |unit| {
                change(unit);
                None
            });
        }

        /// `CanStandOn` (0xa1e75): walkable terrain, passable units and no other herd member (the `input` units) there.
        fn stand(&self, handle: u64, tile: EeHerdPoint, members: &[u32]) -> bool {
            let (Ok(x), Ok(y)) = (u16::try_from(tile.mX), u16::try_from(tile.mY)) else { return false };
            let pos = crate::ids::TilePos::new(x, y);
            let Some(nodes) = self.with_unit(handle, |w, mover| stand_nodes(w, mover, pos, members)).flatten() else {
                return false;
            };
            nodes
                .into_iter()
                .all(|(unit, blocked)| crate::units::unit_calls::game::is_passable_by(unit, handle) && !blocked)
        }

        /// `GiveGoal` (0xa31b4): a live, enabled, placed animal takes the goal and starts the action; else the goal is
        /// deleted.
        fn give_goal(&self, handle: u64, goal: u64, keep: bool, action: i64) -> bool {
            let ok = self
                .with_unit(handle, |_, u| u.unit.mHitPoints > 0 && !u.complex.mIsDisabled && u.rts.mTileX != -10000)
                .unwrap_or(false);
            if ok {
                crate::units::goals::ee_units_unit_set_goal(handle, goal, keep, 0);
                crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), handle, action);
                let class = crate::units::rec::unit_class_handle(handle);
                crate::units::uck_kinds::game::action_changed(class, handle);
                return true;
            }
            if goal != 0 {
                crate::units::goal_obj::goal_delete(goal);
            }
            false
        }

        /// `EEGetUnitsInRectangle(rect, units, filter, false)` (not made unique) over the
        /// map's unit regions, each region's units from its last.
        fn units_in_rect(&self, rect: EeHerdRect, continent: u16, huntable: bool, moving: bool) -> Vec<u64> {
            let EeHerdRect { mBottom: bottom, mLeft: left, mRight: right, mTop: top } = rect;
            let Some(cm) =
                self.tick.inspect_world(|w| crate::astar::world_view::RegisteredManager::in_world(w).record())
            else {
                return Vec::new();
            };
            let mut units = Vec::new();
            let mut pending = Vec::new();
            self.tick.select(crate::cp::place_world::Grid, |_, grid| {
                grid.visit_units((left, top, right, bottom), |w, v, x, y| {
                    let c = v.class_in(w);
                    let facts = FilterUnit {
                        on_map: (x as u32) < cm.width && (y as u32) < cm.height,
                        domains: c.map_or(0, |c| c.domains()),
                        unit_type: c.map_or(0, |c| c.unit_type()) as u32,
                        category: c.map_or(0, |c| c.category()) as u32,
                        player_id: v.player_in(w).map_or(0, |p| p.id()),
                        hit_points: v.hit_points() as i32,
                    };
                    // Without the grid, continent tests consult the area store and
                    // emit hull notes. Keep that entire ordered pass outside World.
                    if continent != 0 && cm.continent_ids.is_none() {
                        let waypoints = if moving { v.waypoint_count() as i64 } else { 0 };
                        pending.push((v.handle(), x, y, facts, waypoints));
                    } else if herd_filter(
                        huntable,
                        moving,
                        continent,
                        &facts,
                        || cm.grid_continent_id(x, y).unwrap_or_default(),
                        || v.waypoint_count() as i64,
                    ) {
                        units.push(v.handle());
                    }
                })
            });
            for (unit, x, y, facts, waypoints) in pending {
                if herd_filter(
                    huntable,
                    moving,
                    continent,
                    &facts,
                    || self.tick.inspect_world(|w| cm.continent_id_at_in(w, EePoint { x: x as i32, y: y as i32 })),
                    || waypoints,
                ) {
                    units.push(unit);
                }
            }
            units
        }
    }

    impl<T: HerdAccess> AreaBounds for Game<T> {
        fn hull_contains(&mut self, x: i32, y: i32) -> bool {
            self.tick.hull_contains(self.herd, EeHullPoint::new(x, y))
        }
        fn hull_bounds(&mut self) -> EeHerdRect {
            self.bounds(self.herd)
        }
        fn random_long(&mut self, min: i32, max: i32) -> i32 {
            self.assets.random.generate_int(min, max)
        }
        fn map_tile(&mut self, x: i32, y: i32) -> bool {
            self.map_at(x, y).is_some()
        }
    }
    impl<T: HerdAccess> HerdHost for Game<T> {
        fn this(&self) -> u64 {
            self.herd
        }
        fn animal_fields(&mut self, animal: u64) -> ee_data::tables::EeDataAnimalFields {
            ee_data::db_tables::animals().fields(animal).unwrap_or_default()
        }
        fn unit(&mut self, u: u64) -> EeHerdUnit {
            let mut r = EeHerdUnit::default();
            self.read_unit(u, |w, u| unit_record(w, u, &mut r));
            r
        }
        fn resolve_members(&mut self, ids: &[u32]) -> Vec<u64> {
            self.tick.select(HerdMembers(ids), |_, handles| handles).expect("herd roster")
        }
        fn resolve(&mut self, id: u32) -> u64 {
            self.tick.select(SavedMember(id), |_, handle| handle).unwrap_or(0)
        }
        fn reference(&mut self, u: u64) {
            crate::units::unit_calls::shims::reference(u as usize);
        }
        fn dereference(&mut self, u: u64) {
            crate::units::unit_calls::shims::dereference(u as usize);
        }
        fn set_herd(&mut self, u: u64, herd: u64) {
            self.edit_unit(u, |u| u.complex.mHerd = crate::ids::HerdHandle::from_u64(herd))
        }
        fn join(&mut self, unit: u64, herd: u64) -> (bool, u32) {
            self.tick.change(JoinHerd { unit, herd })
        }
        fn set_graze(&mut self, u: u64, t: u32) {
            self.edit_unit(u, |u| u.complex.mGrazeTime = t)
        }
        fn set_growth(&mut self, u: u64, growth: f32) {
            crate::units::cu_world::set_growth(&mut crate::units::cu_body::game::Game::default(), u, growth);
        }
        fn draw(&mut self) -> f32 {
            self.assets.random.generate()
        }
        fn game_time(&mut self) -> i32 {
            self.runtime.time.unwrap_or(-1)
        }
        fn continent_of(&mut self, u: u64) -> u16 {
            let (x, y) = self.read_unit(u, |_, u| u.tile_xy()).unwrap_or_default();
            self.tick.inspect_world(|w| {
                let Some(r) = crate::astar::world_view::RegisteredManager::in_world(w).record() else { return 0 };
                if (x as u32) < r.width && (y as u32) < r.height {
                    r.continent_id_at_in(w, EePoint { x: x as i32, y: y as i32 })
                } else {
                    0
                }
            })
        }
        fn continent_at(&mut self, x: i32, y: i32) -> u16 {
            self.tick.inspect_world(|w| {
                crate::astar::world_view::RegisteredManager::in_world(w)
                    .record()
                    .map_or(0, |r| r.continent_id_at_in(w, EePoint { x, y }))
            })
        }
        fn continent(&mut self, id: u16) -> Option<(i64, EeHerdRect)> {
            let (c, category) = self.tick.inspect_world(|w| {
                let r = crate::astar::world_view::RegisteredManager::in_world(w).record()?;
                let c = r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize]
                    .get(id as usize)
                    .copied()
                    .filter(|&h| h != 0)?;
                let cat = w.areas().continent(c).map_or(0, |co| i64::from(co.rec.category));
                Some((c, cat))
            })?;
            Some((category, self.bounds(c)))
        }
        fn area(&mut self, id: u32) -> u64 {
            self.tick.inspect_world(|w| {
                crate::astar::world_view::RegisteredManager::in_world(w).record().map_or(0, |r| r.tables().area(id))
            })
        }
        fn map_edge(&mut self) -> u64 {
            let r = self
                .tick
                .inspect_world(|w| crate::astar::world_view::RegisteredManager::in_world(w).record())
                .expect("the continent manager's record is registered");
            r.random_continent(5, &self.assets.random)
        }
        fn area_create(&mut self, tiles: &[EeHerdPoint]) {
            let points: Vec<_> = tiles.iter().map(|t| EePoint { x: t.mX, y: t.mY }).collect();
            self.tick.update_world(|w| crate::astar::cm_host::area_create_in(w, self.herd, &points));
        }
        fn num_tiles(&mut self) -> i64 {
            self.tick.inspect_world(|w| {
                objects::area_ref_in(w.areas(), w.towns(), self.herd).map_or(0, |a| i64::from(a.tiles.set.size()))
            })
        }
        fn closest_hull(&mut self, x: i32, y: i32) -> (i32, i32) {
            self.tick.closest_hull(self.herd, EeHullPoint::new(x, y)).map(|p| (p.x, p.y)).unwrap_or_default()
        }
        fn nearest_prey(&mut self, hunter: u64, herds: &[u64]) -> Vec<u64> {
            let (members, measurements) =
                self.tick.select(NearestPrey { hunter, herds }, |_, result| result).expect("prey roster");
            measurements.commit();
            members
        }
        fn tiles(&mut self) -> Vec<EeHerdPoint> {
            let mut points = Vec::new();
            self.tick.inspect_world(|w| {
                if let Some(area) = objects::area_ref_in(w.areas(), w.towns(), self.herd) {
                    area.tiles.set.points(ee_base::sparse::set::PointList::All(1), &mut points);
                }
            });
            points.into_iter().map(|p| EeHerdPoint { mX: p.x, mY: p.y }).collect()
        }
        fn units_in_rect(&mut self, rect: EeHerdRect, continent: u16, huntable: bool, moving: bool) -> Vec<u64> {
            Self::units_in_rect(self, rect, continent, huntable, moving)
        }
        fn stand(&mut self, u: u64, x: i32, y: i32, members: &[u32]) -> bool {
            Self::stand(self, u, EeHerdPoint { mX: x, mY: y }, members)
        }
        fn media(&mut self, media: u64, load: bool) {
            self.assets.object_media(media as usize, load);
        }
        fn animal(&mut self, index: i32) -> u64 {
            ee_data::db_tables::animals().handle(index)
        }
        fn animal_media(&mut self, animal: u64) -> u64 {
            ee_data::db_tables::animals().media(animal).unwrap_or(0) as u64
        }
        fn flee(&mut self, u: u64) {
            let class = crate::units::rec::unit_class_handle(u);
            crate::units::cls_move_host::ee_units_mv_flee(class, u);
        }
        fn can_damage(&mut self, unit: u64, ammo: i32) -> bool {
            self.read_unit(unit, |w, u| {
                u.class_in(w).is_some_and(|c| {
                    let fields = &c.unit_class().fields;
                    !fields.mIsFlare && w.unit_classes().damage_factor(fields.mFamily as i32, ammo) > 0.0
                })
            })
            .unwrap_or(false)
        }
        fn clear_attacker(&mut self, u: u64) {
            let attacker = self.detach_unit(u, |u| u.complex.mLastAttacker.take());
            if attacker != 0 {
                self.dereference(attacker)
            }
        }
        fn held(&mut self, u: u64, index: usize) -> u64 {
            self.with_unit(u, |w, u| w.units().handle_of_opt(u.complex.mHeldUnits.get(index).copied().flatten()))
                .unwrap_or(0)
        }
        fn waypoint(&mut self, u: u64, index: usize) -> Ge3DPoint {
            let [x, y, z] = self
                .with_unit(u, |_, u| u.waypoints.as_deref()?.get(index).map(|w| w.location))
                .flatten()
                .unwrap_or_default();
            Ge3DPoint { x, y, z }
        }
        fn position(&mut self, u: u64) -> Ge3DPoint {
            self.with_unit(u, |_, u| {
                let m = u.physical_model.location.m;
                Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] }
            })
            .unwrap_or_default()
        }
        fn distance_squared(&mut self, a: u64, b: u64) -> f32 {
            self.with_unit(a, |w, u| {
                let other = w.units().get_by_handle(b)?;
                Some((u.physical_model.location.m, other.physical_model.location.m))
            })
            .flatten()
            .map_or(0., |(ma, mb)| crate::units::u12a_small::game::cu_distance_squared(&ma, &mb))
        }
        fn map_z(&mut self, x: i32, y: i32) -> f32 {
            self.map_at(x, y).map_or(0., |m| crate::units::uu_host::ee_units_uu_host_mesh_z(m, x, y))
        }
        fn map_size(&mut self) -> MapSize {
            self.tick.map_size()
        }
        fn other_herds(&mut self, player: u64) -> Vec<Candidate> {
            self.tick
                .select(Owner::Installed(player), |world, owner| {
                    let p = crate::world::PlayerView::from_player(owner);
                    (0..p.herds_len())
                        .rev()
                        .map(|i| p.herd_handle(i))
                        .filter(|&h| h != self.herd)
                        .map(|handle| {
                            let herd = world.areas().herd_fields(handle).expect("live herd fields");
                            Candidate {
                                handle,
                                animal_id: herd.mAnimalID,
                                animal: herd.mAnimal,
                                continent: herd.mContinent,
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        fn goals(&mut self, u: u64) -> usize {
            crate::units::goals::queue_len(u, 0).unwrap_or(0) as usize
        }
        fn goal_location(&mut self, u: u64, index: usize) -> Option<[f32; 2]> {
            let goal = crate::units::goals::with_queue(u, 0, |q| q.goals[index])?;
            if goal == 0 || crate::units::goal_obj::goal_kind_at(goal as usize) != crate::units::location::GOAL_LOCATION
            {
                return None;
            }
            let p = crate::units::goal_calls::ee_units_location_goal_point(goal);
            Some([p.x, p.y])
        }
        fn physical(&mut self, u: u64) -> [f32; 2] {
            let [x, y, _] = self.read_unit(u, |_, u| u.location()).unwrap_or_default();
            [x, y]
        }
        fn flags(&mut self) -> (bool, bool) {
            self.runtime.transition
        }
        fn goal_attack(&mut self, u: u64, target: u64) -> bool {
            let goal = crate::units::goal_calls::attack(true, u, target, false);
            self.give_goal(u, goal, false, ACTION_INITIAL_ATTACK_STATE)
        }
        fn goal_move(&mut self, u: u64, at: Ge3DPoint, move_goal: MoveGoal) -> bool {
            let goal = crate::units::goal_calls::ee_units_goal_new_location(
                true,
                at.x,
                at.y,
                at.z,
                move_goal.forced,
                move_goal.face,
                move_goal.heading,
                false,
                0,
            );
            self.give_goal(u, goal, move_goal.keep, ACTION_PREPARE_TO_MOVE)
        }
        fn player(&mut self, index: u32) -> u64 {
            self.tick.select(Owner::Slot(index), |_, p| p.as_handle()).unwrap_or(0)
        }
        fn player_id(&mut self, player: u64) -> u32 {
            self.tick.select(Owner::Player(player), |_, p| p.raw_id()).unwrap_or(0)
        }
        fn unit_by_id(&mut self, id: u32) -> u64 {
            self.tick.unit_by_id(id)
        }
        fn animal_on_map(&mut self, u: u64) -> bool {
            is_placed_animal(self.with_unit(u, animal_on_map_facts).flatten())
        }
    }

    impl HerdTickHost for Game<&dyn crate::world::game_hooks::GameWorld> {
        fn area_point(&mut self, area: u64) -> EeHerdPoint {
            crate::astar::cm_inline::sample_point(self.tick, area)
        }
        fn set_grow_time(&mut self, u: u64, t: u32) {
            self.tick.write(std::panic::Location::caller(), &mut |world| {
                if let Some(unit) = world.units_mut().get_by_handle_mut(u) {
                    unit.complex.mGrowTime = t;
                }
            });
        }
        fn formation(&mut self, plan: Formation, ids: &[u32]) -> (Vec<u64>, Vec<Slot>) {
            let mut next = CirclePlacement::Start(plan, ids);
            loop {
                let mut pending = Some(next);
                let mut placement = None;
                self.tick.write(std::panic::Location::caller(), &mut |world| {
                    placement = Some(pending.take().expect("one formation pass").apply_in(world));
                });
                match placement.expect("herd formation") {
                    std::ops::ControlFlow::Break(result) => return result,
                    std::ops::ControlFlow::Continue(circle) => {
                        let radius = self.assets.random.generate() * (2.75 - 1.25) + 1.25;
                        next = CirclePlacement::Resume(circle, radius);
                    }
                }
            }
        }
        fn release_holder(&mut self, u: u64) {
            let mut holder = 0;
            self.tick.read(std::panic::Location::caller(), &mut |world| {
                let units = world.units();
                holder = units.handle_of_opt(units.get_by_handle(u).and_then(|unit| unit.complex.mHolder));
            });
            crate::units::cu_world::release_held(&mut crate::units::cu_body::game::Game::default(), holder, u);
            self.tick.write(std::panic::Location::caller(), &mut |world| {
                holder = UnitKey::Handle(u).edit_in(world, |u| u.complex.mHolder.take());
            });
            if holder != 0 {
                self.dereference(holder)
            }
        }
        fn birth(&mut self, parent: u64, animal: u64) {
            birth(self.tick, parent, animal, self.runtime.time.unwrap_or(0) as u32)
        }
    }

    /// `GiveBirth`'s newborn (0xa3d9c): the animal's class made at the parent's tile for its player, its growth,
    /// grow time and search timer, held by the parent.
    fn birth(owner: &dyn crate::world::game_hooks::GameWorld, parent: u64, animal: u64, now: u32) {
        let Some(fields) = ee_data::db_tables::animals().fields(animal) else { return };
        let mut origin = None;
        owner.read(std::panic::Location::caller(), &mut |w| {
            origin = w.units().get_by_handle(parent).map(|u| {
                (
                    w.unit_classes().handle_at(fields.mUnitType as usize).unwrap_or(0),
                    u.rts.mTileX,
                    u.rts.mTileY,
                    u.rts.mPlayer.and_then(|id| w.player(id)).map_or(0, |p| p.raw_id() as i32),
                )
            });
        });
        let Some((class, x, y, player)) = origin else { return };
        let new = crate::units::uck_dispatch::game::create_unit(class, 0, [x, y], player, false) as u64;
        let mut young = 0;
        owner.read(std::panic::Location::caller(), &mut |world| {
            if world.units().get_by_handle(new).is_some_and(|u| {
                crate::units::kinds::object_kinds_of(u.rts.mObjectKind.mValue)
                    & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT
                    != 0
            }) {
                young = new;
            }
        });
        crate::units::cu_world::set_growth(
            &mut crate::units::cu_body::game::Game::default(),
            young,
            fields.mNewbornGrowth,
        );
        owner.write(std::panic::Location::caller(), &mut |world| {
            let search = crate::world::ClassView::from_world_handle(world, class)
                .map_or(0, |c| c.unit_class().fields.mTargetSearchInterval);
            if let Some(u) = world.units_mut().get_by_handle_mut(young) {
                u.complex.mGrowTime = now.wrapping_add(4000) as u32;
                u.complex.mTargetSearchTimer = search as i32;
            }
        });
        crate::units::cu_small::hold_unit(&mut crate::units::cu_body::game::Game::default(), parent, young);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_chase_keeps_the_circle_and_moves_never_request_a_draw() {
        use crate::cp::herd::Formation;
        use crate::formations::units::{formation_dereference_in, formation_fields_in};
        let mut w = crate::World::new();
        let center = ee_base::math::types::Ge3DPoint { x: 5.0, y: 7.0, z: 9.0 };
        for place in [false, true] {
            let movement = CirclePlacement::Start(Formation::MoveTo { place, radius: 2.0, center }, &[]);
            assert!(movement.apply_in(&mut w).is_break());
            assert!(w.formations.is_empty());
        }
        let mut animal = Box::new(crate::world::Unit::new(true));
        let class_id = crate::ids::ClassId::new(1);
        let mut class = crate::world::UnitClass::new();
        class.fields.mOuterCollisionSphere = 0.5;
        w.unit_classes_mut().insert(class_id, class);
        animal.unit.mUnitClass = Some(class_id);
        let m = &mut animal.physical_model.location.m;
        m[0][3] = center.x;
        m[1][3] = center.y;
        m[2][3] = center.z;
        animal.complex.mGrazeTime = 37;
        let (_, target) = w.units_mut().insert(animal, false);
        assert_eq!(JoinHerd { unit: target, herd: 42 }.apply_in(&mut w), (false, 37));
        for (plan, keep) in [(Formation::Surround { target }, false), (Formation::Chase { target_id: 7 }, true)] {
            w.unit_ids = crate::units::ffi::UnitIds::reload_fixture(&[(7, target)], false);
            let start = CirclePlacement::Start(plan, &[7]);
            let pending = start.apply_in(&mut w).continue_value().unwrap();
            let circle = pending.handle;
            assert_eq!(pending.retain, keep);
            assert_eq!(formation_fields_in(&w, circle).mCenter, [5.0, 7.0, 9.0]);
            assert_eq!(formation_fields_in(&w, circle).mMinRadius, 0.5);
            // Do not resolve member IDs again after yielding for the draw.
            w.unit_ids = Default::default();
            let (members, slots) = CirclePlacement::Resume(pending, 1.75).apply_in(&mut w).break_value().unwrap();
            assert_eq!(members, vec![target]);
            assert_eq!(slots.len(), 1);
            if keep {
                assert_eq!(formation_fields_in(&w, circle).mMinRadius, 1.75);
                formation_dereference_in(&mut w, circle);
            }
            assert!(w.formations.is_empty());
        }
    }

    #[test]
    fn saved_member_selection_observes_shadowing_and_retains_empty_slots() {
        let mut w = crate::World::new();
        let (_, prior) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let (_, current) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let generations = [(42, prior), (42, current)];
        w.unit_ids = crate::units::ffi::UnitIds::reload_fixture(&generations, false);
        let ids = [0xffff_ffff, 42, 7, 42];
        assert_eq!(HerdMembers(&ids).select_in(&w), Some(vec![0, current, 0, current]));
        w.unit_ids = crate::units::ffi::UnitIds::reload_fixture(&generations, true);
        assert_eq!(HerdMembers(&ids).select_in(&w), Some(vec![0, prior, 0, prior]));
        let (_, hunter) = w.areas_mut().alloc_herd(9);
        let (_, prey) = w.areas_mut().alloc_herd(9);
        w.areas_mut().herd_fields_mut(prey).unwrap().mLists.units = ids.to_vec();
        let (members, measurements) = NearestPrey { hunter, herds: &[prey] }.select_in(&w).unwrap();
        measurements.commit();
        assert_eq!(members, [0, prior, 0, prior]);
    }

    #[test]
    fn tile_checks_keep_prepend_order_and_exempt_held_members() {
        let mut w = crate::World::new();
        let cid = crate::ids::ClassId::new(1);
        let mut class = crate::world::UnitClass::new();
        class.fields.mTerrainTypes[3] = true;
        class.fields.mAttack = 17;
        w.unit_classes_mut().insert(cid, class);
        let mut mover = Box::new(crate::world::Unit::new(true));
        mover.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        mover.rts.mUnitID = 41;
        mover.unit.mUnitClass = Some(cid);
        let (id, handle) = w.units_mut().insert(mover, false);
        let (other, member) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        w.units_mut().get_mut(other).unwrap().unit.mComplexUnit = Some(other);
        let mut map = Box::new(crate::world::Map::new(1.0));
        map.rts.mSize = 1;
        map.reserve_tiles(1);
        map.reset_grid(1);
        map.set_grid_slot(0, 0, Some(0));
        let tile = map.tile_mut(0, 0).unwrap();
        tile.set_terrain_type(3);
        tile.add_unit_raw(0);
        tile.add_unit_raw(member);
        w.install_map(map);
        let pos = crate::ids::TilePos::new(0, 0);
        w.unit_ids = crate::units::ffi::UnitIds::reload_fixture(&[(42, member)], false);
        assert_eq!(stand_nodes(&w, w.units().get(id).unwrap(), pos, &[42]), Some(vec![(member, true), (0, false)]));
        w.units_mut().get_mut(other).unwrap().complex.mHolder = Some(id);
        assert_eq!(stand_nodes(&w, w.units().get(id).unwrap(), pos, &[42]), Some(vec![(member, false), (0, false)]));
        w.map_mut().unwrap().tile_mut(0, 0).unwrap().set_terrain_type(2);
        assert_eq!(stand_nodes(&w, w.units().get(id).unwrap(), pos, &[42]), None);
        w.units_mut().get_mut(id).unwrap().complex.mLastAttacker = Some(other);
        let mut info = crate::cp::herd::EeHerdUnit::default();
        unit_record(&w, crate::world::UnitView::from_world_handle(&w, handle).unwrap(), &mut info);
        assert_eq!((info.unit_id, info.attack, info.last_attacker), (41, 17, member));
    }

    fn boat() -> FilterUnit {
        FilterUnit { on_map: true, domains: 4, unit_type: 0x6c, category: 1, player_id: 2, hit_points: 5 }
    }

    #[test]
    fn the_filter_takes_living_sea_units_of_its_kind() {
        let b = boat();
        assert!(herd_filter(true, false, 0, &b, || unreachable!(), || unreachable!()));
        assert!(herd_filter(true, false, 0, &FilterUnit { unit_type: 0xd3, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { unit_type: 0x6e, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { domains: 1, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { on_map: false, ..b }, || 0, || 0));
        assert!(!herd_filter(true, false, 0, &FilterUnit { hit_points: 0, ..b }, || 0, || 0));
        // not huntable: any non-gaia ship but submarines and sea animals
        assert!(herd_filter(false, false, 0, &FilterUnit { unit_type: 9, ..b }, || 0, || 0));
        assert!(!herd_filter(false, false, 0, &FilterUnit { player_id: 0, ..b }, || 0, || 0));
        assert!(!herd_filter(false, false, 0, &FilterUnit { category: 0x1b, ..b }, || 0, || 0));
    }

    #[test]
    fn the_filter_asks_the_continent_and_the_waypoints_only_when_needed() {
        let b = boat();
        assert!(herd_filter(true, true, 3, &b, || 3, || 2));
        assert!(!herd_filter(true, true, 3, &b, || 4, || unreachable!()));
        assert!(!herd_filter(true, true, 0, &b, || unreachable!(), || 1));
    }
}
