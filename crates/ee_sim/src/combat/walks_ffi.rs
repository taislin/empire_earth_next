//! The C ABI of the decisions (`decide.rs`) and the walks (`walks.rs`): records in, results back by value; the walks'
//! world through host tables of C callbacks (`EeCombat*Host`, filled per call by the C++: `ctx` is its state,
//! every handle a C++ pointer). Nothing is kept after a call returns.

use crate::combat::store;
use crate::combat::walks::*;

// ---- the new target search

/// `EEFindNewTarget`'s calls that are not reads of the views (see `TargetHost`): the screen and the tests.
pub trait TargetCallbacks {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
    fn screen(&mut self, unit: EeCombatHandle) -> bool;
    fn check_target(&mut self, unit: EeCombatHandle, skip_kind: bool) -> TargetCheck;
    fn attacked_by(&mut self, unit: EeCombatHandle) -> bool;
    fn can_target_class(&mut self, unit: EeCombatHandle) -> bool;
    fn foundation(&mut self, unit: EeCombatHandle) -> bool;
    fn seen(&mut self, unit: EeCombatHandle) -> bool;
    fn part_left_out(&mut self, unit: EeCombatHandle) -> bool;
    fn can_attack_class(&mut self, unit: EeCombatHandle) -> bool;
    fn ignored(&mut self, unit: EeCombatHandle) -> bool;
}

/// `EEFindNewTarget`'s world: the map's unit regions (`gWorld.mMap->mUnitRegions`, regions.rs, live for the walk)
/// and the callbacks (units/uu_search.rs).
pub struct TargetWorld<'r, 'c, C: TargetCallbacks + ?Sized> {
    pub unit_regions: &'r crate::combat::regions::EeCombatUnitRegions,
    pub calls: &'c mut C,
}

impl<C: TargetCallbacks + ?Sized> TargetWorld<'_, '_, C> {
    fn table(&self) -> &crate::combat::regions::EeCombatUnitRegions {
        self.unit_regions
    }
    fn with_unit<R>(&self, unit: EeCombatHandle, f: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R) -> R {
        crate::combat::world_views::inspect_or_global(self.calls.world_owner(), |w| {
            f(w, crate::world::UnitView::from_world_handle(w, unit).expect("a candidate unit"))
        })
    }
}

impl<C: TargetCallbacks + ?Sized> TargetHost for TargetWorld<'_, '_, C> {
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
    fn screen(&mut self, unit: EeCombatHandle) -> bool {
        self.calls.screen(unit)
    }
    fn multiple(&mut self, unit: EeCombatHandle) -> bool {
        // its class's `mTileSize > 1` (a region's complex unit, read in place)
        self.with_unit(unit, |w, u| u.class_in(w).expect("a candidate's class").unit_class().fields.mTileSize > 1)
    }
    fn unit_id(&mut self, unit: EeCombatHandle) -> u32 {
        crate::combat::world_views::inspect_or_global(self.calls.world_owner(), |w| store::unit_of_in(w, unit))
            .map_or(0, |r| r.id)
    }
    fn check_target(&mut self, t: u64, skip_kind: bool) -> TargetCheck {
        self.calls.check_target(t, skip_kind)
    }
    fn attacked_by(&mut self, t: u64) -> bool {
        self.calls.attacked_by(t)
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
    fn part_left_out(&mut self, t: u64) -> bool {
        self.calls.part_left_out(t)
    }
    fn can_attack_class(&mut self, t: u64) -> bool {
        self.calls.can_attack_class(t)
    }
    fn ignored(&mut self, t: u64) -> bool {
        self.calls.ignored(t)
    }
}
