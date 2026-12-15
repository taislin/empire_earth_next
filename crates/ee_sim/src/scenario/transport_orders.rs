//! Unit orders issued during scenario tasks. Each effect run owns its pending
//! load and rejected lists. Unit IDs are resolved again after callbacks.
use crate::ids::GoalId;
use crate::scenario::effect_types::LoadKind;
use crate::unit_ids::EEUnitActionID::kActionPrepareToMove;

pub trait TransportOrders {
    fn can_heal(&mut self, healer: u32, target: u32) -> bool;
    fn order_heal(&mut self, healer: u32, target: u32);
    fn clear_load(&mut self);
    fn push_load(&mut self, unit: u32);
    fn load_count(&mut self) -> usize;
    fn load_unit_id(&mut self, index: usize) -> u32;
    /// Returns true when a new goal needs assigning to the container.
    fn prepare_load_goal(&mut self, kind: LoadKind, target: u32) -> bool;
    fn load_goal_valid(&mut self) -> bool;
    fn assign_load_goal(&mut self, target: u32);
    fn assign_load_clone(&mut self, unit: u32);
    fn delete_load_goal(&mut self);
    fn filter_loadable(&mut self, target: u32);
    fn has_rejected_units(&mut self) -> bool;
    fn move_rejected(&mut self, tile: [i32; 2]);
    fn queue_aircraft(&mut self, unit: u32, point: [f32; 2], forced: bool);
    fn takeoff_to(&mut self, unit: u32, point: [f32; 2], forced: bool, skip_carried: bool);
    fn order_unload(&mut self, unit: u32, point: [f32; 2]);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: crate::scenario::host::Host> TransportOrders for T {
    fn can_heal(&mut self, healer: u32, target: u32) -> bool {
        self.record(Trace::CanHeal, &[i64::from(healer), i64::from(target)]) != 0
    }
    fn order_heal(&mut self, healer: u32, target: u32) {
        self.record(Trace::Heal, &[i64::from(healer), i64::from(target)]);
    }
    fn clear_load(&mut self) {
        self.record(Trace::LoadClear, &[]);
    }
    fn push_load(&mut self, unit: u32) {
        self.record(Trace::LoadPush, &[i64::from(unit)]);
    }
    fn load_count(&mut self) -> usize {
        self.record(Trace::LoadCount, &[]).max(0) as usize
    }
    fn load_unit_id(&mut self, index: usize) -> u32 {
        self.record(Trace::LoadAt, &[index as i64]) as u32
    }
    fn prepare_load_goal(&mut self, kind: LoadKind, target: u32) -> bool {
        self.record(Trace::LoadGoal, &[kind as i64, i64::from(target)]) != 0
    }
    fn load_goal_valid(&mut self) -> bool {
        self.record(Trace::GoalValid, &[]) != 0
    }
    fn assign_load_goal(&mut self, target: u32) {
        self.record(Trace::SetGoal, &[i64::from(target), i64::from(kActionPrepareToMove as i32)]);
    }
    fn assign_load_clone(&mut self, unit: u32) {
        self.record(Trace::SetGoalClone, &[i64::from(unit), i64::from(kActionPrepareToMove as i32)]);
    }
    fn delete_load_goal(&mut self) {
        self.record(Trace::GoalDelete, &[]);
    }
    fn filter_loadable(&mut self, target: u32) {
        self.record(Trace::LoadFilter, &[i64::from(target)]);
    }
    fn has_rejected_units(&mut self) -> bool {
        self.record(Trace::RejectedCount, &[]) > 0
    }
    fn move_rejected(&mut self, [x, y]: [i32; 2]) {
        self.record(Trace::RejectedMove, &[i64::from(x), i64::from(y)]);
    }
    fn queue_aircraft(&mut self, unit: u32, [x, y]: [f32; 2], forced: bool) {
        self.record(
            Trace::AirQueue,
            &[i64::from(unit), i64::from(x.to_bits()), i64::from(y.to_bits()), i64::from(forced)],
        );
    }
    fn takeoff_to(&mut self, unit: u32, [x, y]: [f32; 2], forced: bool, skip_carried: bool) {
        self.record(
            Trace::LocationGoal,
            &[
                i64::from(unit),
                i64::from(x.to_bits()),
                i64::from(y.to_bits()),
                i64::from(forced),
                i64::from(skip_carried),
            ],
        );
    }
    fn order_unload(&mut self, unit: u32, [x, y]: [f32; 2]) {
        self.record(Trace::Unload, &[i64::from(unit), i64::from(x.to_bits()), i64::from(y.to_bits())]);
    }
}

fn load_kind(kind: LoadKind) -> u8 {
    use crate::unit_ids::EEUnitGoalKind::{kGoalLoadGarrison, kGoalLoadTransport};
    match kind {
        LoadKind::Garrison => kGoalLoadGarrison as u8,
        LoadKind::Transport => kGoalLoadTransport as u8,
    }
}

/// Keep the original goal handle, including its arena generation, only when
/// the live goal is the requested kind.
fn matching_goal(kind: LoadKind, current: Option<(u8, GoalId)>) -> Option<GoalId> {
    current.filter(|&(existing, _)| existing == load_kind(kind)).map(|(_, goal)| goal)
}

fn aircraft_queues(
    point: [f32; 2],
    forced: bool,
    mut clear: impl FnMut(u32),
    mut enqueue: impl FnMut(u32, [f32; 2], bool),
    delay: impl FnOnce(usize, i32),
) {
    clear(0);
    clear(1);
    enqueue(0, point, forced);
    enqueue(1, point, forced);
    delay(1, 1);
}

/// Discard an unusable unload goal before clearing the unit's old goals.
/// The fallback keeps the original point, not the integer unload tile.
fn unload_destination(
    target: &crate::scenario::effect::EffectUnit,
    goal: u64,
    can_unload: impl FnOnce(u64) -> bool,
    delete: impl FnOnce(u64),
    clear: impl FnOnce(),
    move_goal: impl FnOnce() -> u64,
) -> u64 {
    let unload = target.transport && target.cargo > 0 && can_unload(goal);
    if !unload {
        delete(goal);
    }
    clear();
    if unload {
        goal
    } else {
        move_goal()
    }
}

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::scenario::{
        entry::ScenarioGame,
        group_orders::{plan_group, GroupOrders},
        host::EeScenarioHost,
        unit_effects::UnitEffects,
        world_views::{ScenarioContext, ScenarioUnit::PlayerBucket},
    };
    use crate::unit_ids::EEUnitActionID::{kActionTakeoff, kActionTurnToFaceHealee};
    use crate::units::{goal_calls, goal_obj, goals, group_host, group_obj, rust_goal::GoalAction};

    fn location(owner: &dyn crate::world::game_hooks::GameWorld, [x, y]: [f32; 2], forced: bool) -> u64 {
        goal_calls::goal_new_location_in(
            owner,
            true,
            crate::units::location::EeUnitsLocationGoal {
                location: [x, y, 0.],
                forced_move: forced,
                ..Default::default()
            },
        )
    }

    fn prepare_transport(scene: ScenarioContext<'_>, target: u32, group: u64, load: &mut Vec<u64>) -> (u64, u64) {
        scene.saved_unit(target as i32, |world, handle| {
            if let Some(group) = world.groups().get_raw(group) {
                load.extend(group.units.iter().copied().filter(|&unit| unit != handle));
            }
            let Some(unit) = world.units().get_by_handle(handle) else { return (0, 0) };
            let class = unit.unit.mUnitClass.and_then(|id| world.class(id)).filter(|c| {
                crate::units::kinds::EE_UNIT_CLASS_KINDS
                    .get(c.fields.mCategory as usize)
                    .is_some_and(|bits| *bits & crate::units::kinds::EE_CLASS_KIND_TRANSPORT != 0)
            });
            (class.map_or(0, crate::world::UnitClass::as_handle), world.units().handle_of_opt(unit.unit.mComplexUnit))
        })
    }

    impl<G: ScenarioGame> TransportOrders for EeScenarioHost<'_, G> {
        fn can_heal(&mut self, healer: u32, target: u32) -> bool {
            crate::units::uu_fill::game::ee_units_lf_can_heal(
                self.scene.complex_unit(healer),
                self.scene.complex_unit(target),
            ) != 0
        }
        fn order_heal(&mut self, healer: u32, target: u32) {
            let target_unit = self.scene.complex_unit(target);
            let goal = goal_calls::heal_in(self.scene.owner(), true, target_unit);
            self.ctx.run_state_mut().expect("effect run").mUnitGoal = goal;
            self.clear_queue(healer, 0);
            self.apply_unit_goal(healer);
            self.unit_action(healer, kActionTurnToFaceHealee as i32);
        }
        fn clear_load(&mut self) {
            self.ctx.run_state_mut().expect("effect run").lists().load.clear();
        }
        fn push_load(&mut self, unit: u32) {
            let handle = self.scene.complex_unit(unit);
            self.ctx.run_state_mut().expect("effect run").lists().load.push(handle);
        }
        fn load_count(&mut self) -> usize {
            self.ctx.run_state_mut().expect("effect run").lists().load.len()
        }
        fn load_unit_id(&mut self, index: usize) -> u32 {
            let handle = self.ctx.run_state_mut().expect("effect run").lists().load[index];
            self.scene.owner().inspect(|world| world.units().get_by_handle(handle).map_or(u32::MAX, |u| u.rts.mUnitID))
        }
        fn prepare_load_goal(&mut self, kind: LoadKind, target: u32) -> bool {
            let owner = self.scene.owner();
            let current = self
                .scene
                .complex(PlayerBucket(target), |world, _, u| {
                    let key = u.complex.mGoalState?;
                    Some((world.goals().get(key)?.kind, key))
                })
                .flatten();
            if let Some(key) = matching_goal(kind, current) {
                let goal = key.to_raw();
                let state = self.ctx.run_state_mut().expect("effect run");
                state.mGoal = goal;
                for unit in state.lists().load.clone() {
                    goal_obj::invoke_in(owner, goal, GoalAction::LoadAddUnit, (unit, 0));
                }
                return false;
            }
            let container = self.scene.complex_unit(target);
            let mut load = std::mem::take(&mut self.ctx.run_state_mut().expect("effect run").lists().load);
            let goal = goal_calls::new_load_in(owner, load_kind(kind), true, container, &mut load);
            let state = self.ctx.run_state_mut().expect("effect run");
            state.lists().load = load;
            state.mGoal = goal;
            true
        }
        fn load_goal_valid(&mut self) -> bool {
            crate::units::load::is_valid(self.ctx.run_state_mut().expect("effect run").mGoal)
        }
        fn assign_load_goal(&mut self, target: u32) {
            self.clear_goals(target, 0);
            let unit = self.scene.complex_unit(target);
            let goal = self.ctx.run_state_mut().expect("effect run").mGoal;
            goals::unit_set_goal_in(self.scene.owner(), unit, goals::QueueEntry { index: 0, goal }, false);
            self.unit_action(target, kActionPrepareToMove as i32);
        }
        fn assign_load_clone(&mut self, unit: u32) {
            self.clear_goals(unit, 0);
            let src = self.ctx.run_state_mut().expect("effect run").mGoal;
            let goal = goal_obj::clone_goal_in(self.scene.owner(), src);
            let handle = self.scene.complex_unit(unit);
            goals::unit_set_goal_in(self.scene.owner(), handle, goals::QueueEntry { index: 0, goal }, false);
            self.unit_action(unit, kActionPrepareToMove as i32);
        }
        fn delete_load_goal(&mut self) {
            let goal = self.ctx.run_state_mut().expect("effect run").mGoal;
            goal_obj::delete_goal_in(self.scene.owner(), goal);
        }
        fn filter_loadable(&mut self, target: u32) {
            self.clear_load();
            let state = self.ctx.run_state_mut().expect("effect run");
            let (class, transport) =
                prepare_transport(self.scene, target, state.mGroup as u64, &mut state.lists().load);
            // Already rejected units from earlier groups stay in this run.
            let lists = state.lists();
            let mut load = std::mem::take(&mut lists.load);
            let mut rejected = std::mem::take(&mut lists.rejected);
            crate::units::ucn_noted::filter_loadable_list(class, &mut load, transport, &mut rejected);
            let lists = self.ctx.run_state_mut().expect("effect run").lists();
            lists.load = load;
            lists.rejected = rejected;
        }
        fn has_rejected_units(&mut self) -> bool {
            !self.ctx.run_state_mut().expect("effect run").lists().rejected.is_empty()
        }
        fn move_rejected(&mut self, tile: [i32; 2]) {
            let state = self.ctx.run_state_mut().expect("effect run");
            group_obj::finish(&mut group_host::GameGroups, state.mGroup);
            for i in 0..state.lists().rejected.len() {
                let unit = state.lists().rejected[i];
                group_obj::add_member(&mut group_host::GameGroups, state.mGroup, unit, true);
            }
            self.group_keep_mobile();
            let goal = location(self.scene.owner(), tile.map(|v| v as f32), true);
            let state = self.ctx.run_state_mut().expect("effect run");
            state.mGroupGoal = goal;
            plan_group::<G>(state, kActionPrepareToMove as i32);
        }
        fn queue_aircraft(&mut self, unit: u32, point: [f32; 2], forced: bool) {
            let scene = self.scene;
            let owner = scene.owner();
            aircraft_queues(
                point,
                forced,
                |queue| self.clear_queue(unit, queue),
                |queue, p, forced| {
                    let goal = location(owner, p, forced);
                    let cx = scene.complex_unit(unit);
                    goals::unit_queue_goal_in(owner, cx, goals::QueueEntry { index: queue as usize, goal });
                },
                |queue, delay| {
                    let cx = scene.complex_unit(unit);
                    goals::change_timer_in(owner, cx, queue, goals::TimerUpdate::Extend { delay });
                },
            );
        }
        fn takeoff_to(&mut self, unit: u32, point: [f32; 2], forced: bool, skip_carried: bool) {
            let goal = location(self.scene.owner(), point, forced);
            self.ctx.run_state_mut().expect("effect run").mUnitGoal = goal;
            self.clear_goals(unit, 0);
            self.apply_unit_goal(unit);
            if !skip_carried || self.scene.effect_unit(unit).unwrap_or_default().container.is_none() {
                self.unit_action(unit, kActionTakeoff as i32);
            }
        }
        fn order_unload(&mut self, unit: u32, point: [f32; 2]) {
            let owner = self.scene.owner();
            let transport = self.scene.complex_unit(unit);
            let goal = goal_calls::unload_in(owner, true, transport, point.map(|v| v as i32));
            self.ctx.run_state_mut().expect("effect run").mUnitGoal = goal;
            let target = self.scene.effect_unit(unit).unwrap_or_default();
            let destination = unload_destination(
                &target,
                goal,
                |goal| goal_obj::invoke_in(owner, goal, GoalAction::UnloadCanUnload, (0, 0)) != 0,
                |goal| goal_obj::delete_goal_in(owner, goal),
                || self.clear_goals(unit, 0),
                || location(owner, point, true),
            );
            self.ctx.run_state_mut().expect("effect run").mUnitGoal = destination;
            self.apply_unit_goal(unit);
            self.unit_action(unit, kActionPrepareToMove as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::effect::EffectUnit;
    use std::cell::RefCell;

    #[test]
    fn only_a_matching_load_goal_is_reused_with_its_generation() {
        let key = GoalId::from_parts(9, 0x1234_5678);
        let existing = Some((7, key));
        assert_eq!(matching_goal(LoadKind::Transport, existing), Some(key));
        assert_eq!(matching_goal(LoadKind::Garrison, existing), None);
        assert_eq!(matching_goal(LoadKind::Garrison, None), None);
        assert_eq!(load_kind(LoadKind::Garrison), 12);
    }

    #[test]
    fn aircraft_clear_both_queues_before_rebuilding_and_delaying_the_second() {
        let events = RefCell::new(Vec::new());
        aircraft_queues(
            [-0., 4.75],
            true,
            |queue| events.borrow_mut().push(("clear", queue)),
            |queue, point, forced| {
                assert_eq!(point.map(f32::to_bits), [(-0.0f32).to_bits(), 4.75f32.to_bits()]);
                assert!(forced);
                events.borrow_mut().push(("queue", queue));
            },
            |queue, delay| {
                assert_eq!((queue, delay), (1, 1));
                events.borrow_mut().push(("delay", queue as u32));
            },
        );
        assert_eq!(events.into_inner(), [("clear", 0), ("clear", 1), ("queue", 0), ("queue", 1), ("delay", 1)]);
    }

    #[test]
    fn unload_checks_cargo_before_probing_and_deletes_before_the_move_fallback() {
        for (transport, cargo, allowed) in [(false, 1, true), (true, 0, true), (true, 1, false), (true, 1, true)] {
            let target = EffectUnit { transport, cargo, ..Default::default() };
            let events = RefCell::new(Vec::new());
            let goal = unload_destination(
                &target,
                42,
                |id| {
                    assert_eq!(id, 42);
                    events.borrow_mut().push("probe");
                    allowed
                },
                |id| {
                    assert_eq!(id, 42);
                    events.borrow_mut().push("delete");
                },
                || events.borrow_mut().push("clear"),
                || {
                    events.borrow_mut().push("move");
                    43
                },
            );
            let log = events.into_inner();
            if !transport || cargo == 0 {
                assert_eq!(log, ["delete", "clear", "move"]);
                assert_eq!(goal, 43);
            } else if allowed {
                assert_eq!(log, ["probe", "clear"]);
                assert_eq!(goal, 42);
            } else {
                assert_eq!(log, ["probe", "delete", "clear", "move"]);
                assert_eq!(goal, 43);
            }
        }
    }
}
