//! Typed writes. Keep the input value in the digest even when the store
//! resolves its final value from the class or stats inside the world borrow.
use super::{ActionNote, ActionReads};
use crate::units::update_views::{PendingStore, UnitStore};
impl ActionReads<'_> {
    fn store(&mut self, edit: PendingStore, tag: ActionNote, value: i64) {
        #[cfg(not(test))]
        edit.commit(self.owner, self.host.unit, self.host.class, (tag as i32, value, 0));
        #[cfg(test)]
        {
            let _ = edit;
            self.note(tag, value, 0);
        }
    }
    pub(super) fn set_physics_order(&mut self, value: u32) {
        self.store(PendingStore::Ready(UnitStore::PhysicsOrder(value)), ActionNote::SetPhysicsOrder, i64::from(value));
    }
    pub(super) fn set_work_timer(&mut self, value: i32) {
        self.store(PendingStore::Ready(UnitStore::WorkTimer(value)), ActionNote::SetWorkTimer, i64::from(value));
    }
    pub(super) fn set_physics_action(&mut self, value: u32) {
        self.store(
            PendingStore::Ready(UnitStore::PhysicsAction(value)),
            ActionNote::SetPhysicsAction,
            i64::from(value),
        );
    }
    pub(super) fn set_target_search_timer(&mut self, value: i32) {
        self.store(
            PendingStore::Ready(UnitStore::SearchTimer(value)),
            ActionNote::SetTargetSearchTimer,
            i64::from(value),
        );
    }
    pub(super) fn set_next_trigger_time(&mut self, value: i32) {
        self.store(
            PendingStore::Ready(UnitStore::NextTrigger(value as u32)),
            ActionNote::SetNextTriggerTime,
            i64::from(value),
        );
    }
    pub(super) fn clear_heading(&mut self) {
        self.store(PendingStore::Ready(UnitStore::ClearHeading), ActionNote::ClearHeading, 0);
    }
    pub(super) fn set_rotting(&mut self, value: i32) {
        self.store(PendingStore::Ready(UnitStore::Rotting(value)), ActionNote::SetRotting, i64::from(value));
    }
    pub(super) fn clear_arrived(&mut self) {
        self.store(PendingStore::Ready(UnitStore::ClearArrived), ActionNote::ClearArrived, 0);
    }
    pub(super) fn set_resource_amount(&mut self, value: i32) {
        self.store(
            PendingStore::Ready(UnitStore::ResourceAmount(value)),
            ActionNote::SetResourceAmount,
            i64::from(value),
        );
    }
    pub(super) fn set_production_time(&mut self, value: i32) {
        self.store(
            PendingStore::Ready(UnitStore::ProductionTime(value)),
            ActionNote::SetProductionTime,
            i64::from(value),
        );
    }
    pub(super) fn clear_shift_queued(&mut self) {
        self.store(PendingStore::Ready(UnitStore::ClearShiftQueued), ActionNote::ClearShiftQueued, 0);
    }
    pub(super) fn set_exiting_unit(&mut self, value: i32) {
        self.store(PendingStore::Ready(UnitStore::ExitingUnit(value)), ActionNote::SetExitingUnit, i64::from(value));
    }
    pub(super) fn clear_f220(&mut self) {
        self.store(PendingStore::Ready(UnitStore::ClearF220), ActionNote::ClearF220, 0);
    }
    pub(super) fn set_commandable(&mut self, value: bool) {
        self.store(PendingStore::Ready(UnitStore::Commandable(value)), ActionNote::SetCommandable, i64::from(value));
    }
    pub(super) fn make_commandable(&mut self) {
        self.store(PendingStore::Ready(UnitStore::Commandable(true)), ActionNote::MakeCommandable, 0);
    }
    pub(super) fn reset_heal_search(&mut self) {
        self.store(PendingStore::HealDelay, ActionNote::ResetHealSearch, 0);
    }
    pub(super) fn set_conversion_start(&mut self, value: i32) {
        self.store(PendingStore::ConversionStart, ActionNote::SetConversionStart, i64::from(value));
    }
    pub(super) fn set_flight_time_stats(&mut self) {
        self.store(PendingStore::FlightTime, ActionNote::SetFlightTimeStats, 0);
    }
    pub(super) fn set_ammunition(&mut self) {
        self.store(PendingStore::Ammunition, ActionNote::SetAmmunition, 0);
    }
    pub(super) fn stop(&mut self) {
        self.store(PendingStore::Halt, ActionNote::Stop, 0);
    }
    pub(super) fn herd_attack_back(&mut self) {
        self.note(ActionNote::HerdAttackBack, 0, 0);
        #[cfg(not(test))]
        crate::cp::herd_game::unit_herd_act_in(self.owner, self.host.unit, true);
    }
    pub(super) fn herd_unit_hit(&mut self) {
        self.note(ActionNote::HerdUnitHit, 0, 0);
        #[cfg(not(test))]
        crate::cp::herd_game::unit_herd_act_in(self.owner, self.host.unit, false);
    }
    pub(super) fn cancel_paths(&mut self) {
        self.note(ActionNote::CancelPaths, 0, 0);
        #[cfg(not(test))]
        crate::units::waypoints::cancel_paths(self.host.unit);
    }
    pub(super) fn fly_check_path(&mut self) {
        self.note(ActionNote::FlyCheckPath, 0, 0);
        #[cfg(not(test))]
        crate::units::waypoints::fly_check_path(self.host.unit);
    }
    pub(super) fn unit_next_waypoint(&mut self) {
        self.note(ActionNote::UnitNextWaypoint, 0, 0);
        #[cfg(not(test))]
        self.host.step(|step| {
            if let Some(u) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
                u.complex.mCollisionResolutionCount = 0.;
                if let Some(list) = u.waypoints.as_deref_mut() {
                    list.pop_front();
                }
            }
        });
    }
    pub(super) fn death_effect(&mut self) {
        self.note(ActionNote::DeathEffect, 0, 0);
        #[cfg(not(test))]
        {
            use crate::world::effects::{EffectPlace, EffectRequest};
            let unit = self.host.unit;
            let death = self.host.inspect_link(|w, _| {
                let u = crate::world::UnitView::from_world_handle(w, unit)?;
                if !u.is_complex() {
                    return None;
                }
                let graphic_effect = crate::world::ClassView::from_world_handle(w, self.host.class)?.effect_handle(1);
                Some((w.shared.effects, graphic_effect))
            });
            if let Some((effects, graphic_effect)) = death {
                effects.create(&EffectRequest {
                    graphic_effect,
                    place: EffectPlace::Unit { unit, keeps_unit: false, tag_point: 0, goal_index: 0 },
                });
            }
        }
    }
}
