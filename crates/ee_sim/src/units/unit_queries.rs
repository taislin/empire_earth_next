//! Resolve a fresh unit view for each query. The dispatching class can differ
//! from the unit's class. Calls into goals and the random stream run separately.

use crate::world::UnitView;
#[cfg(not(test))]
use crate::world::{ClassView, WorldView};
#[derive(Clone, Copy)]
pub struct UnitQueries {
    pub unit: u64,
    pub class: u64,
}

/// Resolve a handle once for this borrow. The class dispatching the action
/// may still exist after a unit vanishes, or differ from its current class.
pub(super) struct Target<'w> {
    pub world: &'w crate::World,
    unit: Option<crate::ids::UnitId>,
    dispatch: u64,
}

impl<'w> Target<'w> {
    pub(super) fn unit(&self) -> Option<&'w crate::world::Unit> {
        self.world.units().get(self.unit?)
    }

    pub(super) fn current_goal(&self) -> super::goal_obj::GoalLink<'w> {
        super::goal_obj::GoalLink::read(self.world, self.unit().and_then(|u| u.complex.mGoalState))
    }

    pub(super) fn owner(&self) -> Option<&'w crate::world::Player> {
        let id = self.unit()?.rts.mPlayer?;
        self.world.player(id).or_else(|| self.world.player_by_handle(self.world.player_handle(id)))
    }

    pub(super) fn stats(&self) -> Option<&'w crate::world::stats_fields::EeUnitsUnitClassUpgradeFields> {
        Some(&self.world.upgrade(self.unit()?.unit.mStats?.raw_u64())?.fields)
    }

    pub(super) fn view(&self) -> Option<UnitView<'w>> {
        UnitView::from_world_id(self.world, self.unit?)
    }

    fn bomber(&self) -> bool {
        self.world
            .unit_classes()
            .by_handle(self.dispatch)
            .and_then(|c| self.world.class(c.links.mProjectileClass?))
            .is_some_and(|p| p.fields.mCategory == 11)
    }

    fn fleeing_bomber_needs_control(&self) -> bool {
        self.bomber()
            && self.view().is_some_and(|u| {
                u.is_complex()
                    && u.class_in(self.world).is_some()
                    && !u.commandable()
                    && u.complex_fields().mFlightTime != 0
            })
    }

    #[cfg(not(test))]
    pub(super) fn inspect_class<R>(
        self,
        f: impl FnOnce(&crate::World, UnitView<'_>, ClassView<'_>, Option<ClassView<'_>>) -> Option<R>,
    ) -> Option<R> {
        let unit = self.view()?;
        if !unit.is_complex() {
            return None;
        }
        let class = unit.class_in(self.world)?;
        let host = ClassView::from_world_handle(self.world, self.dispatch);
        f(self.world, unit, class, host)
    }

    pub(super) fn dispatch(&self) -> Option<super::rec::ClassUnit<'w>> {
        Some(super::rec::ClassUnit {
            world: self.world,
            class: self.world.unit_classes().by_handle(self.dispatch)?,
            unit: self.unit(),
        })
    }
}

/// A missing unit, including a stale handle, tests type zero. Empty
/// sets can still match that type.
#[derive(Clone, Copy)]
pub struct UnitMembership {
    pub unit: u64,
    pub index: usize,
}

impl UnitMembership {
    fn matches(self, target: Target<'_>) -> bool {
        let kind = target
            .unit()
            .and_then(|unit| target.world.class(unit.unit.mUnitClass?))
            .map_or(0, |class| class.fields.mUnitType);
        crate::app::unit_sets::contains_in(target.world, self.index, kind)
    }

    pub fn resolve(self, world: &crate::World) -> bool {
        self.matches(UnitQueries { unit: self.unit, class: 0 }.resolve(world))
    }

    pub fn read(self) -> bool {
        UnitQueries { unit: self.unit, class: 0 }.inspect_target(|target| self.matches(target))
    }
}

impl UnitQueries {
    pub(super) fn resolve<'w>(&self, world: &'w crate::World) -> Target<'w> {
        Target { world, unit: world.units().id_of_handle(self.unit), dispatch: self.class }
    }

    pub(super) fn inspect_target<R>(&self, read: impl FnOnce(Target<'_>) -> R) -> R {
        crate::world::game_hooks::with_world(|world| read(self.resolve(world)))
    }
}

#[cfg(not(test))]
impl UnitQueries {
    pub(crate) fn inspect_link<R>(&self, f: impl FnOnce(&crate::World, Option<&crate::world::unit::Unit>) -> R) -> R {
        self.inspect_target(|target| f(target.world, target.unit()))
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub(crate) struct ActionQueries<'a> {
    pub unit: u64,
    pub class: u64,
    pub owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
}

#[cfg(not(test))]
impl ActionQueries<'_> {
    fn queries(&self) -> UnitQueries {
        UnitQueries { unit: self.unit, class: self.class }
    }
    pub(super) fn resolve<'w>(&self, world: &'w crate::World) -> Target<'w> {
        self.queries().resolve(world)
    }
    pub(super) fn inspect_target<R>(&self, read: impl FnOnce(Target<'_>) -> R) -> R {
        match self.owner {
            Some(owner) => owner.inspect(|world| read(self.resolve(world))),
            None => self.queries().inspect_target(read),
        }
    }
    pub(super) fn inspect_link<R>(&self, f: impl FnOnce(&crate::World, Option<&crate::world::unit::Unit>) -> R) -> R {
        self.inspect_target(|target| f(target.world, target.unit()))
    }
    fn inspect<R>(
        &self,
        f: impl FnOnce(&crate::World, UnitView<'_>, ClassView<'_>, Option<ClassView<'_>>) -> Option<R>,
    ) -> Option<R> {
        self.inspect_target(|target| target.inspect_class(f))
    }
    pub(super) fn step<R>(&self, apply: impl FnOnce(super::step::UnitStep<'_>) -> R) -> R {
        match self.owner {
            Some(owner) => owner.update(|world| apply(super::step::UnitStep::for_tick(world, self.unit))),
            None => super::step::UnitStep::live(self.unit, apply),
        }
    }
    pub(crate) fn animation(&self) -> u32 {
        self.inspect(|_, u, _, _| Some(u.complex_fields().mAnimation)).unwrap_or_default()
    }
    pub(crate) fn outside_attack_animation(&self) -> bool {
        self.inspect_target(|target| {
            let animation = target
                .view()
                .filter(|u| u.is_complex() && u.class_in(target.world).is_some())
                .map_or(0, |u| u.complex_fields().mAnimation);
            animation != super::uc_anim::UnitGraphic::attack_set(target.world, target.unit())
        })
    }
    pub(crate) fn swimming(&self) -> bool {
        match self.owner {
            Some(owner) => owner.inspect(|w| crate::units::pm_host::is_swimming_in(w, self.unit)),
            None => crate::units::pm_host::is_swimming(self.unit),
        }
    }
    pub(crate) fn can_idle_armed(&self) -> bool {
        self.inspect(|_, _, _, host| {
            let host = host?;
            Some(!host.land_building() || host.unit_class().fields.mAttack > 0)
        })
        .unwrap_or(true)
    }
    pub(crate) fn fire_over_walls(&self) -> bool {
        self.inspect(|_, u, _, _| Some(u.stats()?.upgrade().fields.mCanFireOverWalls)).unwrap_or_default()
    }
    pub(crate) fn is_wall(&self) -> bool {
        self.inspect(|_, _, class, _| Some(class.wall())).unwrap_or_default()
    }
    pub(crate) fn rotting_time(&self) -> i32 {
        self.inspect(|_, _, _, host| Some(host?.unit_class().fields.mRottingTime)).unwrap_or_default()
    }
    pub(crate) fn path_attempts_exceeded(&self) -> bool {
        let Some((attempts, call)) = self.inspect(|w, u, _, _| {
            let goal = crate::units::goal_obj::GoalLink::read(w, u.goal_id());
            let call = goal.prepare(crate::units::rust_goal::GoalAction::MaxPathAttempts);
            Some((goal.record.map_or(0, |g| g.path_attempts), call))
        }) else {
            return false;
        };
        attempts as u32 > call.invoke((0, 0)) as i32 as u32
    }
    pub(crate) fn class_resource_amount(&self) -> i32 {
        self.inspect(|_, _, class, _| Some(class.unit_class().fields.mResourceAmount)).unwrap_or_default()
    }
    pub(crate) fn no_heading(&self) -> bool {
        self.inspect(|_, u, _, _| Some(u.complex_fields().mInitialContactHeading == -10000.0)).unwrap_or_default()
    }
    pub(crate) fn world_clearing(&self) -> bool {
        self.inspect(|w, _, _, _| Some(WorldView::from_world(w)?.clearing())).unwrap_or_default()
    }
    pub(crate) fn queued_goals(&self) -> bool {
        self.inspect_link(|_, u| u.and_then(|u| u.owned_goal_queue(0)).map(crate::units::goals::EeUnitsGoalQueue::len))
            .is_some_and(|n| n > 1)
    }
    pub(crate) fn death_effect(&self) -> bool {
        self.inspect_target(|target| target.dispatch().is_some_and(|ctx| !ctx.class.links.mDeathEffect.is_null()))
    }
    pub(crate) fn death_sound(&self) -> bool {
        self.inspect_link(|w, u| {
            u.and_then(|u| w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)))
                .is_some_and(|s| !s.links.mDeathSound.is_null())
        })
    }
    pub(crate) fn blood_stain(&self) -> bool {
        self.inspect_link(|w, u| {
            u.and_then(|u| w.class(u.unit.mUnitClass?)).is_some_and(|c| !c.links.mBloodStainEffect.is_null())
        })
    }
    pub(crate) fn domains(&self) -> u8 {
        self.inspect(|_, _, class, _| Some(class.unit_class().fields.mDomains)).unwrap_or_default()
    }
    pub(crate) fn category(&self) -> u32 {
        self.inspect(|_, _, class, _| Some(class.unit_class().fields.mCategory)).unwrap_or_default()
    }
    pub(crate) fn container(&self) -> bool {
        self.inspect(|w, u, _, _| Some(w.units().handle_of_opt(u.complex_fields().mContainer) != 0)).unwrap_or_default()
    }
    pub(crate) fn resource_amount(&self) -> i32 {
        self.inspect(|_, u, _, _| Some(u.unit_fields().mResourceAmount)).unwrap_or_default()
    }
    pub(crate) fn is_human(&self) -> bool {
        self.inspect(|w, u, _, _| {
            Some(u.player_in(w)?.player().kind.mKind == crate::units::player_kind::EeUnitsPlayerKindTag::Human)
        })
        .unwrap_or_default()
    }
    pub(crate) fn build_queue_empty(&self) -> bool {
        self.inspect(|_, u, _, _| Some(u.complex_fields().mCitizenBuildQueue.is_empty())).unwrap_or_default()
    }
    pub(crate) fn aircraft_carrier(&self) -> bool {
        self.inspect(|_, _, class, _| Some(class.ai_kind() == 0xf)).unwrap_or_default()
    }
    pub(crate) fn exiting_unit(&self) -> i32 {
        self.inspect(|_, u, _, _| Some(u.complex_fields().mExitingUnitID)).unwrap_or_default()
    }
    pub(crate) fn carrier_traffic(&self, require_clearance: bool) -> bool {
        self.inspect(|_, u, class, _| {
            Some(
                matches!(class.unit_class().fields.mAirTrafficType, 2 | 4)
                    && (!require_clearance || u.complex_fields().mIsClearanceGranted),
            )
        })
        .unwrap_or_default()
    }
    pub(crate) fn waypoints(&self) -> usize {
        self.inspect_link(|_, u| {
            u.and_then(|u| u.waypoints.as_deref()).map(crate::units::waypoints::EeUnitsWaypoints::len)
        })
        .unwrap_or(0)
    }
    pub(crate) fn home_base(&self) -> bool {
        self.inspect_link(|_, u| u.is_some_and(|u| u.complex.mHomeBase.is_some()))
    }
    pub(crate) fn bomber(&self) -> bool {
        self.inspect_target(|target| target.bomber())
    }
    pub(crate) fn fleeing_bomber_needs_control(&self) -> bool {
        self.inspect_target(|target| target.fleeing_bomber_needs_control())
    }
    pub(crate) fn pending_conversion_time(&self) -> Option<i32> {
        self.inspect(|world, u, _, _| {
            Some(
                (u.complex_fields().mConversionStartTime == 0)
                    .then(|| WorldView::from_world(world).map_or(0, |w| w.game_time() as i32)),
            )
        })
        .unwrap_or(Some(0))
    }
    pub(crate) fn command(&self) -> u32 {
        self.inspect(|_, u, _, _| Some(u.command_type())).unwrap_or_default()
    }
    pub(crate) fn goal_kind(&self) -> i32 {
        self.inspect(|w, u, _, _| Some(u.goal_in(w).map_or(-1, |g| i32::from(g.0)))).unwrap_or_default()
    }
    pub(crate) fn unit_type(&self) -> u32 {
        self.inspect(|_, _, class, _| Some(class.unit_class().fields.mUnitType)).unwrap_or_default()
    }
    pub(crate) fn herd(&self) -> bool {
        self.inspect(|_, u, _, _| Some(u.herd_handle() != 0)).unwrap_or_default()
    }
    pub(crate) fn gather_time_2(&self) -> i32 {
        self.inspect(|_, u, _, _| Some(u.stats()?.upgrade().fields.mGatherTimes[2])).unwrap_or_default()
    }
    pub(crate) fn has_next_part(&self) -> bool {
        self.inspect(|w, u, _, _| Some(w.units().handle_of_opt(u.complex_fields().mNextPart) != 0)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ClassId;
    use crate::world::{Unit, UnitClass, World};

    #[test]
    fn fleeing_bombers_use_the_dispatch_projectile_and_the_live_aircraft() {
        let mut world = World::new();
        let projectile = ClassId::new(3);
        let mut bomb = UnitClass::new();
        bomb.fields.mCategory = 11;
        world.unit_classes_mut().insert(projectile, bomb);
        let mut bomber = UnitClass::new();
        bomber.links.mProjectileClass = Some(projectile);
        let class = world.unit_classes_mut().insert(ClassId::new(1), bomber);
        let current = ClassId::new(2);
        world.unit_classes_mut().insert(current, UnitClass::new());
        let mut plane = Box::new(Unit::new(true));
        plane.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        plane.unit.mUnitClass = Some(current);
        plane.complex.mIsCommandable = false;
        plane.complex.mFlightTime = 3;
        let (id, unit) = world.units_mut().insert(plane, true);
        let q = UnitQueries { unit, class };
        assert!(q.resolve(&world).fleeing_bomber_needs_control());
        world.units_mut().get_mut(id).unwrap().complex.mIsCommandable = true;
        assert!(!q.resolve(&world).fleeing_bomber_needs_control());
        world.units_mut().remove(id);
        assert!(q.resolve(&world).bomber());
        assert!(!q.resolve(&world).fleeing_bomber_needs_control());
    }

    #[test]
    fn current_goal_resolves_the_bound_generation_and_never_a_reused_slot() {
        use crate::unit_ids::EEUnitGoalKind as K;
        let mut world = World::new();
        let id = world.goals_mut().alloc(K::kGoalLocation as u8, true, 9);
        let point = [12.5, 0., -0.];
        world.goals_mut().set_kind_state(
            id.to_raw(),
            crate::world::GoalKind::Location(crate::units::location::EeUnitsLocationGoal {
                location: point,
                yaw: 0.75,
                ..Default::default()
            }),
        );
        let mut object = Box::new(Unit::new(true));
        object.complex.mGoalState = Some(id);
        let (_, unit) = world.units_mut().insert(object, true);
        let query = UnitQueries { unit, class: 0 };
        let goal = query.resolve(&world).current_goal();
        assert!(goal.is_kind(K::kGoalLocation));
        let movement = goal.movement().unwrap();
        assert_eq!(movement.location.map(f32::to_bits), point.map(f32::to_bits));
        assert_eq!(movement.yaw, 0.75);
        let prepared = goal.prepare(crate::units::rust_goal::GoalAction::Location);
        world.goals_mut().remove(id);
        let replacement = world.goals_mut().alloc(K::kGoalGather as u8, false, 11);
        assert_ne!(id, replacement);
        let stale = query.resolve(&world).current_goal();
        assert!(!stale.is_kind(K::kGoalGather));
        assert_eq!(stale.gather_resource(), 0);
        assert!(stale.movement().is_none());
        // A missing service leaves the dump's seeded point untouched.
        assert_eq!(prepared.point([9.; 3]), [9.; 3]);
    }

    #[test]
    fn action_and_unit_classes_resolve_independently_through_retirement() {
        let mut world = World::new();
        let action = world.unit_classes_mut().insert(ClassId::new(1), UnitClass::new());
        let other = ClassId::new(2);
        let current = world.unit_classes_mut().insert(other, UnitClass::new());
        let mut object = Box::new(Unit::new(true));
        object.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        object.unit.mUnitClass = Some(other);
        let (id, unit) = world.units_mut().insert(object, true);
        let query = UnitQueries { unit, class: action };
        let target = query.resolve(&world);
        assert_eq!(target.dispatch().unwrap().class.as_handle(), action);
        assert_eq!(target.view().unwrap().class_in(&world).unwrap().handle(), current);
        assert_eq!(target.unit().unwrap().as_handle(), unit);
        assert!(target.stats().is_none());
        let retained = world.units_mut().remove(id).unwrap();
        let (replacement, _) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        assert_ne!(id, replacement);
        let target = query.resolve(&world);
        assert!(target.view().is_none());
        assert!(target.dispatch().unwrap().unit.is_none());
        drop(retained);
    }
}
