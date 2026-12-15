//! Orders issued to the active group of a scenario effect run.

use crate::unit_ids::EEUnitKindFlag as Kind;
#[cfg(not(test))]
use crate::{
    scenario::{run_state::EeScenarioRunState, unit_effects::UnitEffects, world_views as views},
    unit_ids::EEUnitActionID as Action,
    units::{ag_host as ag, goal_calls as goals, group_host as go, group_obj, rec},
};

pub trait GroupOrders {
    fn group_count(&mut self) -> u32;
    fn group_keep_mobile(&mut self);
    fn prepare_task_unit(&mut self, id: u32);
    fn new_task_group(&mut self, player: u32);
    fn group_add_tasked(&mut self, id: u32);
    fn group_add(&mut self, id: u32);
    fn group_unit(&mut self, index: u32) -> Option<u32>;
    fn group_first(&mut self) -> Option<u32>;
    fn group_can_gather(&mut self, target: u32) -> bool;
    fn group_gather(&mut self, target: u32);
    fn group_attack(&mut self, target: u32);
    fn group_spread(&mut self, x: i32, y: i32);
    fn order_repair(&mut self, id: u32, target: u32);
    fn group_dropoff(&mut self, target: u32);
    fn acknowledge_group(&mut self, player: u32);
    fn group_patrol_point(&mut self, target: u32);
    fn group_patrol_to(&mut self, player: u32, x: f32, y: f32, require_on_map: bool);
    fn group_move(&mut self, x: f32, y: f32, normal: bool);
    fn update_active_units(&mut self);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: crate::scenario::host::Host> GroupOrders for T {
    fn group_count(&mut self) -> u32 {
        self.record(Trace::GroupCount, &[]) as u32
    }
    fn group_keep_mobile(&mut self) {
        self.record(Trace::GroupKeepMobile, &[]);
    }
    fn prepare_task_unit(&mut self, id: u32) {
        self.record(Trace::TaskPrepare, &[i64::from(id)]);
    }
    fn new_task_group(&mut self, player: u32) {
        self.record(Trace::GroupNew, &[i64::from(player)]);
    }
    fn group_add_tasked(&mut self, id: u32) {
        self.record(Trace::GroupAddTasked, &[i64::from(id)]);
    }
    fn group_add(&mut self, id: u32) {
        self.record(Trace::GroupAdd, &[i64::from(id)]);
    }
    fn group_unit(&mut self, index: u32) -> Option<u32> {
        u32::try_from(self.record(Trace::GroupUnit, &[i64::from(index as i32)])).ok()
    }
    fn group_first(&mut self) -> Option<u32> {
        u32::try_from(self.record(Trace::GroupFirst, &[])).ok()
    }
    fn group_can_gather(&mut self, target: u32) -> bool {
        self.record(Trace::GroupCanGather, &[i64::from(target)]) != 0
    }
    fn group_gather(&mut self, target: u32) {
        self.record(Trace::GroupGather, &[i64::from(target)]);
    }
    fn group_attack(&mut self, target: u32) {
        self.record(Trace::GroupAttack, &[i64::from(target)]);
    }
    fn group_spread(&mut self, x: i32, y: i32) {
        self.record(Trace::GroupSpread, &[i64::from(x), i64::from(y)]);
    }
    fn order_repair(&mut self, id: u32, target: u32) {
        self.record(Trace::Repair, &[i64::from(id), i64::from(target)]);
    }
    fn group_dropoff(&mut self, target: u32) {
        self.record(Trace::GroupDropoff, &[i64::from(target)]);
    }
    fn acknowledge_group(&mut self, player: u32) {
        self.record(Trace::Acknowledge, &[i64::from(player)]);
    }
    fn group_patrol_point(&mut self, target: u32) {
        self.record(Trace::GroupPatrolPoint, &[i64::from(target)]);
    }
    fn group_patrol_to(&mut self, player: u32, x: f32, y: f32, require_on_map: bool) {
        self.record(
            Trace::GroupPatrolTo,
            &[i64::from(player), i64::from(x.to_bits()), i64::from(y.to_bits()), i64::from(require_on_map)],
        );
    }
    fn group_move(&mut self, x: f32, y: f32, normal: bool) {
        self.record(Trace::GroupMove, &[i64::from(x.to_bits()), i64::from(y.to_bits()), i64::from(normal)]);
    }
    fn update_active_units(&mut self) {
        self.record(Trace::UpdateActive, &[]);
    }
}

#[cfg(not(test))]
pub(crate) fn plan_group<G: crate::scenario::entry::ScenarioGame>(state: &mut EeScenarioRunState, action: i32) {
    group_obj::order_goal(&mut go::GameGroups, state.mGroup, state.mGroupGoal, false, Some(action));
    ag::ee_units_ag_plan(G::GROUP_MARKER, state.mGroup as u64);
}

#[cfg(not(test))]
pub(crate) fn clear_group_goal(state: &mut EeScenarioRunState) {
    group_obj::clear_goal(&mut go::GameGroups, state.mGroup);
}

#[cfg(not(test))]
impl<G: crate::scenario::entry::ScenarioGame> GroupOrders for crate::scenario::host::EeScenarioHost<'_, G> {
    fn group_count(&mut self) -> u32 {
        go::ee_units_group_len(self.ctx.run_state_mut().expect("effect run").mGroup)
    }
    fn group_keep_mobile(&mut self) {
        ag::ee_units_ag_keep_mobile(self.ctx.run_state_mut().expect("effect run").mGroup as u64);
    }
    fn prepare_task_unit(&mut self, id: u32) {
        let (player, complex) = self.scene.saved_unit(id as i32, |w, handle| {
            let Some(unit) = rec::unit_in(w, handle) else { return (0, 0) };
            (rec::player_handle_in(w, unit.rts.mPlayer), w.units().handle_of_opt(unit.unit.mComplexUnit))
        });
        crate::units::player_kind::detach_unit(player, complex);
        self.set_disabled(id, false);
        self.set_commandable(id, true);
        let deletable = self.scene.effect_unit(id).unwrap_or_default().deletable;
        self.set_deletable(id, deletable);
    }

    fn new_task_group(&mut self, player: u32) {
        let state = self.ctx.run_state_mut().expect("effect run");
        let owner = || self.scene.player(player as usize).unwrap_or(0);
        state.mGroup = group_obj::new(&mut go::GameGroups, crate::world::group::GroupKind::Active, owner(), 0);
        go::with_lists(owner(), |lists| lists.pending.push(state.mGroup as u64));
    }
    fn group_add_tasked(&mut self, id: u32) {
        if let Some(unit) = self.scene.effect_unit(id) {
            if unit.air && unit.command == Action::kActionIdle as u32 && unit.complex() {
                self.scene.owner().update(|world| service_aircraft(world, unit.complex_handle));
            }
        }
        self.group_add(id);
    }
    fn group_add(&mut self, id: u32) {
        let state = self.ctx.run_state_mut().expect("effect run");
        group_obj::add_member(&mut go::GameGroups, state.mGroup, self.scene.complex_unit(id), true);
    }
    fn group_unit(&mut self, index: u32) -> Option<u32> {
        let group = self.ctx.run_state_mut().expect("effect run").mGroup;
        self.scene.owner().inspect(|world| {
            let handle = *world.groups().get_raw(group as u64)?.units.get(index as usize)?;
            Some(world.units().get_by_handle(handle)?.rts.mUnitID)
        })
    }
    fn group_first(&mut self) -> Option<u32> {
        self.group_unit(0)
    }
    fn group_can_gather(&mut self, target: u32) -> bool {
        let group = self.ctx.run_state_mut().expect("effect run").mGroup;
        can_gather(
            |kind| group_obj::find_unit_with_flags(&mut go::GameGroups, group, kind as u32),
            |worker| {
                let Some((unit, [x, y])) = target_tile(self.scene, target) else { return false };
                crate::units::eu_body::game::run_can_gather((worker, unit), (i64::from(x), i64::from(y)), (true, false))
            },
        )
    }
    fn group_gather(&mut self, target: u32) {
        let (_, [x, y]) = target_tile(self.scene, target).unwrap_or_default();
        self.group_spread(x, y);
        let state = self.ctx.run_state_mut().expect("effect run");
        clear_group_goal(state);
        state.mGroupGoal = goals::gather(true, self.scene.saved_unit(target as i32, |_, unit| unit), 0);
        plan_group::<G>(state, Action::kActionGatherResource as i32);
    }
    fn group_attack(&mut self, target: u32) {
        let state = self.ctx.run_state_mut().expect("effect run");
        let (unit, [x, y]) = target_tile(self.scene, target).unwrap_or_default();
        ag::ee_units_ag_spread_around_unit(G::GROUP_MARKER, state.mGroup as u64, unit, x, y);
        clear_group_goal(state);
        let (first, target) =
            self.scene.saved_unit(target as i32, |world, unit| (group_obj::unit_at(world, state.mGroup, 0), unit));
        state.mGroupGoal = goals::attack(true, first, target, false);
        plan_group::<G>(state, Action::kActionAttackEnemyUnit as i32);
    }
    fn group_spread(&mut self, x: i32, y: i32) {
        let state = self.ctx.run_state_mut().expect("effect run");
        ag::ee_units_ag_spread_around_tile(G::GROUP_MARKER, state.mGroup as u64, x, y, 0);
    }
    fn order_repair(&mut self, id: u32, target: u32) {
        let (repairer, target) = self.scene.saved_unit(target as i32, |world, target| {
            let repairer = views::ScenarioUnit::PlayerBucket(id).complex_in(world).map_or(0, |(h, _)| h);
            (repairer, target)
        });
        crate::units::cu_cargo::order_repair(&mut crate::units::cu_body::game::Game::default(), repairer, target);
        self.unit_action(id, Action::kActionIdle as i32);
    }
    fn group_dropoff(&mut self, target: u32) {
        let (_, [x, y]) = target_tile(self.scene, target).unwrap_or_default();
        self.group_spread(x, y);
        let state = self.ctx.run_state_mut().expect("effect run");
        clear_group_goal(state);
        state.mGroupGoal = goals::gather(true, 0, self.scene.complex_unit(target));
        plan_group::<G>(state, Action::kActionDropoffResource as i32);
    }
    fn acknowledge_group(&mut self, player: u32) {
        let group = self.ctx.run_state_mut().expect("effect run").mGroup;
        crate::units::upgrade_media::GroupCue::ScenarioOrder(group as u64)
            .play(crate::units::player_units::Roster::Slot(player as usize));
    }
    fn group_patrol_point(&mut self, target: u32) {
        self.group_keep_mobile();
        let state = self.ctx.run_state_mut().expect("effect run");
        let (unit, patrol) = self
            .scene
            .complex(views::ScenarioUnit::PlayerBucket(target), |_, c, u| {
                (c, u.complex.mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw))
            })
            .unwrap_or_default();
        state.mGroupGoal = goals::patrol(true, patrol, unit);
        clear_group_goal(state);
        plan_group::<G>(state, Action::kActionMoveToNextPatrolPoint as i32);
    }
    fn group_patrol_to(&mut self, player: u32, x: f32, y: f32, require_on_map: bool) {
        use crate::units::{
            patrol_group::game_add_point,
            player_lists::{player_op, ListOp, PlayerList},
        };
        let state = self.ctx.run_state_mut().expect("effect run");
        state.mGroupGoal = goals::empty_patrol(true);
        let start = self.scene.owner().inspect(|world| {
            let first = group_obj::unit_at(world, state.mGroup, 0);
            world.units().get_by_handle(first).map(|u| [u.rts.mTileX, u.rts.mTileY])
        });
        if let Some([tx, ty]) = patrol_start(start, require_on_map) {
            // A point can dispatch unit logic. Resolve the goal's group again
            // before adding each point and before registering the patrol.
            let patrol = || crate::units::patrol::group(state.mGroupGoal);
            game_add_point(patrol(), tx as f32, ty as f32, player);
            game_add_point(patrol(), x, y, player);
            let group = patrol();
            player_op(
                crate::units::player_units::Roster::OwnerOf(
                    self.scene.owner().inspect(|w| group_obj::unit_at(w, state.mGroup, 0)),
                ),
                PlayerList::Patrols,
                ListOp::Add(group),
            );
        }
        clear_group_goal(state);
        plan_group::<G>(state, Action::kActionMoveToNextPatrolPoint as i32);
    }
    fn group_move(&mut self, x: f32, y: f32, normal: bool) {
        let state = self.ctx.run_state_mut().expect("effect run");
        clear_group_goal(state);
        state.mGroupGoal = goals::ee_units_goal_new_location(true, x, y, 0.0, normal, false, 0.0, false, 0);
        plan_group::<G>(state, Action::kActionPrepareToMove as i32);
    }
    fn update_active_units(&mut self) {
        crate::app::active::Lists::Session(self.scene.owner()).update_active_units();
    }
}

#[cfg(not(test))]
fn target_tile(scene: views::ScenarioContext<'_>, target: u32) -> Option<(u64, [i32; 2])> {
    scene.saved_unit(target as i32, |world, handle| {
        let u = world.units().get_by_handle(handle)?;
        Some((handle, [u.rts.mTileX, u.rts.mTileY]))
    })
}

// The lookup yielding the complex unit and the link used by its stats
// need not point at the same record. Resolve both before mutating either.
fn service_aircraft(world: &mut crate::World, handle: u64) {
    let Some(unit) = crate::units::rec::unit_in(world, handle) else { return };
    let Some(id) = unit.unit.mComplexUnit else { return };
    let fuel = unit.unit.mStats.and_then(|stats| world.upgrade(stats.raw() as u64)).map(|u| u.fields.mFlightTime);
    let ammo = unit.unit.mUnitClass.and_then(|class| world.class(class)).map(|c| c.fields.mAmmunition as u32);
    let Some(plane) = world.units_mut().get_mut(id) else { return };
    if let Some(fuel) = fuel {
        plane.complex.mFlightTime = fuel;
    }
    if let Some(ammo) = ammo {
        plane.complex.mAmmunition = ammo;
    }
}

// Both searches finish before the first gather check, which may run unit logic.
fn can_gather(mut find: impl FnMut(Kind) -> u64, mut can: impl FnMut(u64) -> bool) -> bool {
    [Kind::kUnitKindCitizen, Kind::kUnitKindNavalCitizen].map(&mut find).into_iter().any(|id| id != 0 && can(id))
}

fn patrol_start(start: Option<[i32; 2]>, require_on_map: bool) -> Option<[i32; 2]> {
    start.filter(|tile| !require_on_map || !tile.contains(&-10000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Unit, UnitClass, UnitClassUpgrade};
    use std::cell::Cell;

    #[test]
    fn gather_searches_both_kinds_before_testing_either_and_stops_at_success() {
        for success in [1, 2, 3] {
            let searches = Cell::new(0);
            let mut attempts = Vec::new();
            let possible = can_gather(
                |kind| {
                    let slot = searches.get();
                    let expected = [Kind::kUnitKindCitizen, Kind::kUnitKindNavalCitizen][slot];
                    assert_eq!(kind as u32, expected as u32);
                    searches.set(slot + 1);
                    slot as u64 + 1
                },
                |worker| {
                    assert_eq!(searches.get(), 2);
                    attempts.push(worker);
                    worker == success
                },
            );
            assert_eq!(possible, success <= 2);
            assert_eq!(attempts, if success == 1 { vec![1] } else { vec![1, 2] });
        }
        assert!(!can_gather(|_| 0, |_| panic!("empty search results must be skipped")));
    }

    #[test]
    fn only_area_patrol_rejects_an_off_map_first_member() {
        for tile in [[-10000, 4], [8, -10000]] {
            assert_eq!(patrol_start(Some(tile), true), None);
            assert_eq!(patrol_start(Some(tile), false), Some(tile));
        }
        assert_eq!(patrol_start(None, false), None);
        assert_eq!(patrol_start(Some([0, 7]), true), Some([0, 7]));
    }

    #[test]
    fn aircraft_service_uses_stats_and_class_independently_and_respects_link_generations() {
        let mut world = crate::World::new();
        let mut upgrade = UnitClassUpgrade::new(None);
        upgrade.fields.mFlightTime = 73;
        let stats = world.register_upgrade(upgrade);
        let class_id = crate::ids::ClassId::new(2);
        let mut class = UnitClass::new();
        class.fields.mAmmunition = -1;
        world.unit_classes_mut().insert(class_id, class);
        let (linked, _) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let mut source = Box::new(Unit::new(false));
        source.unit.mComplexUnit = Some(linked);
        source.unit.mStats = crate::ids::StatsHandle::from_raw(stats as usize);
        let (id, handle) = world.units_mut().insert(source, false);
        service_aircraft(&mut world, handle);
        assert_eq!(world.units().get(linked).unwrap().complex.mFlightTime, 73);
        world.remove_upgrade(stats);
        world.units_mut().get_mut(id).unwrap().unit.mUnitClass = Some(class_id);
        service_aircraft(&mut world, handle);
        let plane = &world.units().get(linked).unwrap().complex;
        assert_eq!((plane.mFlightTime, plane.mAmmunition), (73, u32::MAX));
        world.units_mut().remove(linked);
        let (replacement, _) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        world.units_mut().get_mut(replacement).unwrap().complex.mAmmunition = 6;
        service_aircraft(&mut world, handle);
        assert_eq!(world.units().get(replacement).unwrap().complex.mAmmunition, 6);
    }
}
