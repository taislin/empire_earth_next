//! The target searches' world (`search.rs`) over the world views: the unit regions, the unit store's tiles, the
//! candidates' own values and the plain tests; the other tests and the searching unit's calls through
//! [`SearchCallbacks`] (the unit utilities' search bodies, units/uu_search.rs, over the C++'s statements). Every handle
//! a C++ pointer; nothing is kept after a search returns. A unit's tile is the unit store's (`store.rs`).

use crate::combat::search::*;
use crate::combat::store;
use crate::combat::walks::{EeCombatHandle, TargetCheck};

/// The calls of a search that are not reads of the views (see `SearchHost`).
pub trait SearchCallbacks {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
    fn list_links(&mut self, unit: EeCombatHandle) -> [EeCombatHandle; 2];
    fn dummy_head(&mut self, unit: EeCombatHandle) -> bool;
    fn candidate(&mut self, unit: EeCombatHandle) -> bool;
    fn attacked_by(&mut self, unit: EeCombatHandle) -> bool;
    fn can_target_class(&mut self, unit: EeCombatHandle) -> bool;
    fn foundation(&mut self, unit: EeCombatHandle) -> bool;
    fn seen(&mut self, unit: EeCombatHandle) -> bool;
    fn other_continent(&mut self, unit: EeCombatHandle) -> bool;
    fn part_left_out(&mut self, unit: EeCombatHandle) -> bool;
    fn priest(&mut self, unit: EeCombatHandle) -> bool;
    fn can_priest_convert(&mut self, unit: EeCombatHandle) -> bool;
    fn can_attack_class(&mut self, unit: EeCombatHandle) -> bool;
    fn ignored(&mut self, unit: EeCombatHandle) -> bool;
    fn attacks_unit(&mut self, unit: EeCombatHandle) -> bool;
    fn list_target(&mut self, unit: EeCombatHandle) -> TargetCheck;
    fn pursues(&mut self, unit: EeCombatHandle) -> bool;
    fn hit_distance_squared(&mut self, unit: EeCombatHandle, x: f32, y: f32) -> f32;
    fn attack_factor(&mut self, unit: EeCombatHandle) -> f32;
    fn line_blocked(&mut self, unit: EeCombatHandle) -> bool;
    fn reachable(&mut self, unit: EeCombatHandle) -> bool;
    fn ignore(&mut self, unit: EeCombatHandle);
    fn footprint_tile(&mut self, unit: EeCombatHandle) -> (i32, i32);
    fn trace(&mut self, unit: EeCombatHandle, code: i32, score: i32);
}

/// The searches' world: the map's unit regions (`gWorld.mMap->mUnitRegions`, regions.rs, live for the search) and
/// the callbacks.
pub struct SearchWorld<'r, 'c, C: SearchCallbacks + ?Sized> {
    pub unit_regions: Option<&'r crate::combat::regions::EeCombatUnitRegions>,
    pub calls: &'c mut C,
}

impl<C: SearchCallbacks + ?Sized> SearchWorld<'_, '_, C> {
    fn table(&self) -> &crate::combat::regions::EeCombatUnitRegions {
        self.unit_regions.expect("unit_regions required for region search")
    }
    fn with_unit<R>(&self, unit: EeCombatHandle, f: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R) -> R {
        crate::combat::world_views::inspect_or_global(self.calls.world_owner(), |w| {
            f(w, crate::world::UnitView::from_world_handle(w, unit).expect("a candidate"))
        })
    }
}

impl<C: SearchCallbacks + ?Sized> SearchHost for SearchWorld<'_, '_, C> {
    fn regions(&mut self, left: i32, top: i32, right: i32, bottom: i32) -> (i32, i32, i32, i32) {
        self.table().rect(left, top, right, bottom)
    }
    fn region_len(&mut self, x: i32, y: i32) -> i32 {
        self.table().region(x as u32, y as u32).map_or(-1, |r| r.len() as i32)
    }
    fn region_unit(&mut self, x: i32, y: i32, index: i32) -> EeCombatHandle {
        self.table().region(x as u32, y as u32).map_or(0, |r| r[index as usize])
    }
    fn unit_tile(&mut self, unit: EeCombatHandle) -> (i32, i32) {
        // the unit store's record (ee_combat store.rs: every handle here a live complex unit)
        crate::combat::world_views::inspect_or_global(self.calls.world_owner(), |w| store::unit_of_in(w, unit))
            .map_or((0, 0), |r| (r.tile_x, r.tile_y))
    }
    fn unit_position(&mut self, unit: EeCombatHandle) -> (f32, f32) {
        // the candidate's complex unit's location (a region's unit is its own complex unit)
        self.with_unit(unit, |w, u| {
            let p = u.complex_unit_in(w).expect("a candidate with a complex unit").location_in(w);
            (p[0], p[1])
        })
    }
    fn list_links(&mut self, unit: EeCombatHandle) -> [EeCombatHandle; 2] {
        self.calls.list_links(unit)
    }
    fn dummy_head(&mut self, unit: EeCombatHandle) -> bool {
        self.calls.dummy_head(unit)
    }
    fn candidate(&mut self, t: u64) -> bool {
        self.calls.candidate(t)
    }
    fn nature(&mut self, t: u64) -> bool {
        self.with_unit(t, |w, u| u.player_in(w).expect("an owner").id() == 0)
    }
    fn attacked_by(&mut self, t: u64) -> bool {
        self.calls.attacked_by(t)
    }
    fn wall(&mut self, t: u64) -> bool {
        self.with_unit(t, |w, u| {
            let c = u.class_in(w).expect("a candidate's class");
            c.wall() && !c.unit_class().fields.mIsTower
        })
    }
    fn can_target_class(&mut self, t: u64) -> bool {
        self.calls.can_target_class(t)
    }
    fn foundation(&mut self, t: u64) -> bool {
        self.calls.foundation(t)
    }
    fn seen(&mut self, t: u64) -> bool {
        self.calls.seen(t)
    }
    fn other_continent(&mut self, t: u64) -> bool {
        self.calls.other_continent(t)
    }
    fn part_left_out(&mut self, t: u64) -> bool {
        self.calls.part_left_out(t)
    }
    fn priest(&mut self, t: u64) -> bool {
        self.calls.priest(t)
    }
    fn can_priest_convert(&mut self, t: u64) -> bool {
        self.calls.can_priest_convert(t)
    }
    fn can_attack_class(&mut self, t: u64) -> bool {
        self.calls.can_attack_class(t)
    }
    fn ignored(&mut self, t: u64) -> bool {
        self.calls.ignored(t)
    }
    fn attacks_unit(&mut self, t: u64) -> bool {
        self.calls.attacks_unit(t)
    }
    fn list_target(&mut self, t: u64) -> TargetCheck {
        self.calls.list_target(t)
    }
    fn alive(&mut self, t: u64) -> bool {
        self.with_unit(t, |_, u| u.hit_points() > 0)
    }
    fn pursues(&mut self, t: u64) -> bool {
        self.calls.pursues(t)
    }
    fn target(&mut self, unit: EeCombatHandle) -> EeCombatSearchTarget {
        // its class's size and type, its stats' attack and maximum velocity
        self.with_unit(unit, |w, u| {
            let class = u.class_in(w).expect("a candidate's class");
            let size: i32 = class.unit_class().fields.mTileSize;
            let stats = crate::combat::world_views::stats_in(w, &u).expect("a candidate's stats");
            EeCombatSearchTarget {
                multiple: i32::from(size > 1),
                unit_type: class.unit_type() as i32,
                attack: stats.upgrade().fields.mAttack,
                max_velocity: stats.upgrade().fields.mMaxVelocity,
            }
        })
    }
    fn hit_distance_squared(&mut self, unit: EeCombatHandle, x: f32, y: f32) -> f32 {
        self.calls.hit_distance_squared(unit, x, y)
    }
    fn attack_factor(&mut self, unit: EeCombatHandle) -> f32 {
        self.calls.attack_factor(unit)
    }
    fn line_blocked(&mut self, unit: EeCombatHandle) -> bool {
        self.calls.line_blocked(unit)
    }
    fn reachable(&mut self, unit: EeCombatHandle) -> bool {
        self.calls.reachable(unit)
    }
    fn ignore(&mut self, unit: EeCombatHandle) {
        self.calls.ignore(unit)
    }
    fn footprint_tile(&mut self, unit: EeCombatHandle) -> (i32, i32) {
        self.calls.footprint_tile(unit)
    }
    fn trace(&mut self, unit: EeCombatHandle, code: i32, score: i32) {
        self.calls.trace(unit, code, score)
    }
}
