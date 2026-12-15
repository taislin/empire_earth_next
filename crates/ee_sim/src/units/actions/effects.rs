//! Action side effects. Capture tags are only serialized to the USST
//! digest, and never select which operation runs.
use super::{ActionNote, ActionReads};
use crate::units::step::UnitStep;
#[cfg(not(test))]
use crate::units::{uca_air, ucb_release};

impl UnitStep<'_> {
    pub(super) fn note_action(&mut self, tag: ActionNote) {
        if self.capture {
            self.world.shared.recording.unit_notes().action(tag as i32, 0, 0);
        }
    }

    fn prepare_goal_action(
        mut self,
        tag: ActionNote,
        op: crate::units::rust_goal::GoalAction,
    ) -> crate::units::goal_obj::GoalCall {
        self.note_action(tag);
        self.current_goal_call(op)
    }

    fn start_action_goal(mut self) {
        self.note_action(ActionNote::GoalStartTime);
        crate::units::goal_obj::start_current(self.world, self.handle);
    }

    // Fetch both inputs before releasing the world for graphics and the RNG.
    fn animation_source(mut self) -> (u64, usize) {
        self.note_action(ActionNote::PauseAnimation);
        crate::units::update_views::UnitStore::Pause.apply_in(self.world, self.handle);
        self.note_action(ActionNote::RandomAnimationTime);
        let Some(unit) = self.key.and_then(|key| crate::world::UnitView::from_world_id(self.world, key)) else {
            return (0, 0);
        };
        let model = unit.stats().map_or(0, |s| s.links().mModel.as_ptr() as u64);
        (model, unit.complex_fields().mAnimation as usize)
    }

    fn begin_space_fade(mut self) {
        use crate::units::player_rest::CloakChange;
        // Each chain stops at its own first unchanged part.
        self.note_action(ActionNote::CloakChain);
        CloakChange::Cloaked(true).apply_in(self.world.units_mut(), self.handle);
        self.note_action(ActionNote::OpaqueChain);
        CloakChange::Opacity(1.0).apply_in(self.world.units_mut(), self.handle);
    }

    fn finish_path(mut self, hold: Option<u32>) {
        if let Some(time) = hold {
            if let Some(u) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) {
                u.complex.mAnimationTime = time;
            }
        }
        self.note_action(ActionNote::DropPath);
        self.drop_path();
    }
}
impl ActionReads<'_> {
    pub(super) fn note(&mut self, tag: ActionNote, a: i64, b: i64) {
        #[cfg(test)]
        self.host.log.push((tag, a, b));
        #[cfg(not(test))]
        if let Some(owner) = self.capture {
            owner.unit_notes().action(tag as i32, a, b);
        }
    }
    pub(super) fn unit_died(&mut self) {
        self.note(ActionNote::UnitDied, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::uc_create::unit_died(&mut crate::units::uc_body::game::Game::default(), class, unit);
        }
    }
    pub(super) fn find_safe_location(&mut self) {
        self.note(ActionNote::FindSafeLocation, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::uc_create::find_safe_location(&mut crate::units::uc_body::game::Game::default(), unit);
        }
    }
    pub(super) fn release_unit(&mut self) {
        self.note(ActionNote::ReleaseUnit, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            ucb_release::release_unit(&mut crate::units::uc_body::game::Game::default(), class, unit);
        }
    }
    pub(super) fn attacked(&mut self) {
        self.note(ActionNote::Attacked, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::ucn_noted::ee_units_ucn_attacked(class, unit);
        }
    }
    pub(super) fn flee_attacker(&mut self) {
        self.note(ActionNote::FleeAttacker, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::cls_move_host::ee_units_mv_flee_attacker(class, unit);
        }
    }
    pub(super) fn path_to_goal(&mut self) {
        self.note(ActionNote::PathToGoal, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::cls_move_host::ee_units_mv_path_to_goal(class, unit);
        }
    }
    pub(super) fn call_paratroop_plane(&mut self) {
        self.note(ActionNote::CallParatroopPlane, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::uck_dispatch::game::call_paratroop_plane(class, unit);
        }
    }
    pub(super) fn return_to_airport(&mut self) {
        self.note(ActionNote::ReturnToAirport, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            uca_air::air_animal_return(&mut crate::units::uc_body::game::Game::default(), class, unit);
        }
    }
    pub(super) fn air_animal_path(&mut self) {
        self.note(ActionNote::AirAnimalPath, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            uca_air::air_animal_path(&mut crate::units::uc_body::game::Game::default(), class, unit);
        }
    }
    pub(super) fn fly_off_map(&mut self) {
        self.note(ActionNote::FlyOffMap, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::uca_air::game::depart(class, unit);
        }
    }
    pub(super) fn circle_side(&mut self) {
        self.note(ActionNote::CircleSide, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cls_carrier_host::ee_units_cr_circle_side(unit);
        }
    }
    pub(super) fn unit_goal_done(&mut self) {
        self.note(ActionNote::UnitGoalDone, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let player =
                self.host.inspect_link(|w, u| crate::units::rec::player_handle_in(w, u.and_then(|u| u.rts.mPlayer)));
            crate::units::player_kind::unit_goal_done(player, unit);
        }
    }
    pub(super) fn deselect(&mut self) {
        self.note(ActionNote::Deselect, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let player =
                self.host.inspect_link(|w, u| crate::units::rec::player_handle_in(w, u.and_then(|u| u.rts.mPlayer)));
            crate::units::selection::deselect_unit(
                &mut crate::units::group_host::GameGroups::for_owner(self.owner),
                player,
                unit,
            );
        }
    }
    pub(super) fn kill(&mut self, visible: bool) {
        self.note(ActionNote::Kill, i64::from(visible), 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::unit_calls::game::kill(unit, visible, false, false);
        }
    }
    pub(super) fn place_track_decal(&mut self) {
        self.note(ActionNote::PlaceTrackDecal, 0, 0);
        #[cfg(not(test))]
        {
            use crate::world::effects::{EffectPlace, EffectRequest};
            let decal = self.host.inspect_link(|world, u| {
                let u = u?;
                let c = world.class(u.unit.mUnitClass?)?;
                let t = &u.physical_model.location;
                let request = EffectRequest {
                    graphic_effect: c.links.mBloodStainEffect.raw() as u64,
                    place: EffectPlace::TrackDecal {
                        at: ee_base::math::types::Ge3DPoint { x: t.x(), y: t.y(), z: t.z() },
                        unit_type: c.fields.mUnitType,
                        heading: [t.m[0][0], t.m[1][0]],
                    },
                };
                (request.graphic_effect != 0).then_some((world.shared.effects, request))
            });
            if let Some((effects, request)) = decal {
                effects.create(&request);
            }
        }
    }
    pub(super) fn random_animation_time(&mut self) -> u32 {
        #[cfg(test)]
        {
            self.note(ActionNote::PauseAnimation, 0, 0);
            self.note(ActionNote::RandomAnimationTime, 0, 0);
            0
        }
        #[cfg(not(test))]
        {
            let (graphics, random, (model, anim)) = self.host.step(|step| {
                (step.world.shared.graphics.clone(), step.world.shared.random.clone(), step.animation_source())
            });
            let hold = graphics.fields(model).map_or(0, |g| g.mHoldTimes[anim] as i32);
            random.generate_int(0, hold) as u32
        }
    }
    pub(super) fn begin_space_fade(&mut self) {
        #[cfg(test)]
        {
            self.note(ActionNote::CloakChain, 0, 0);
            self.note(ActionNote::OpaqueChain, 0, 0);
        }
        #[cfg(not(test))]
        self.host.step(|step| step.begin_space_fade());
    }
    pub(super) fn move_to_tile_centre(&mut self) {
        self.note(ActionNote::MoveToTileCentre, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::uc_create::move_to_tile_centre(&mut crate::units::uc_body::game::Game::default(), unit);
        }
    }
    pub(super) fn flee(&mut self) {
        self.note(ActionNote::Flee, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::cls_move_host::ee_units_mv_flee(class, unit);
        }
    }
    pub(super) fn find_path(&mut self) {
        self.note(ActionNote::FindPath, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::cls_move_host::ee_units_mv_find_path(class, unit);
        }
    }
    pub(super) fn next_waypoint(&mut self) {
        self.note(ActionNote::NextWaypoint, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::cls_move_host::ee_units_mv_next_waypoint(class, unit);
        }
    }
    pub(super) fn heal(&mut self) {
        self.note(ActionNote::Heal, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::uc_body::heal(&mut crate::units::uc_body::game::Game::default(), class, unit);
        }
    }
    pub(super) fn hide_conversion_effects(&mut self) {
        self.note(ActionNote::HideConversionEffects, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let class = self.host.class;
            crate::units::ucp_people::game::hide_effects(class, unit);
        }
    }
    pub(super) fn class_action_changed(&mut self) {
        self.note(ActionNote::ClassActionChanged, 0, 0);
        #[cfg(not(test))]
        crate::units::uck_kinds::game::action_changed_in(self.owner, self.host.class, self.host.unit);
    }
    #[cfg(not(test))]
    fn prepare_goal(
        &self,
        tag: ActionNote,
        action: crate::units::rust_goal::GoalAction,
    ) -> crate::units::goal_obj::GoalCall {
        self.host.step(|step| step.prepare_goal_action(tag, action))
    }
    pub(super) fn goal_step(&mut self) {
        #[cfg(test)]
        self.note(ActionNote::GoalStep, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let call = self.prepare_goal(ActionNote::GoalStep, crate::units::rust_goal::GoalAction::Step);
            call.invoke_in(self.owner, (unit, 0));
        }
    }
    pub(super) fn face_yaw(&mut self) -> bool {
        #[cfg(test)]
        {
            self.note(ActionNote::FaceYaw, 0, 0);
            self.host.face_yaw
        }
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            let call = self.prepare_goal(ActionNote::FaceYaw, crate::units::rust_goal::GoalAction::FaceYaw);
            call.invoke_in(self.owner, (unit, 0)) != 0
        }
    }
    pub(super) fn goal_start_time(&mut self) {
        #[cfg(test)]
        self.note(ActionNote::GoalStartTime, 0, 0);
        #[cfg(not(test))]
        self.host.step(|step| step.start_action_goal());
    }
    pub(super) fn drop_path(&mut self) {
        self.drop_path_after(None);
    }
    pub(super) fn drop_path_after(&mut self, _hold: Option<u32>) {
        #[cfg(test)]
        self.note(ActionNote::DropPath, 0, 0);
        #[cfg(not(test))]
        self.host.step(|step| step.finish_path(_hold));
    }
    pub(super) fn release_heal_effect(&mut self) {
        self.note(ActionNote::ReleaseHealEffect, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_small::release_heal_effect(&mut crate::units::cu_body::game::Game::default(), unit);
        }
    }
    pub(super) fn animation(&mut self, animation: i32, flag: bool) {
        self.note(ActionNote::SetAnimation, i64::from(animation), i64::from(flag));
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_body::set_animation(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                i64::from(animation),
                -1,
                flag,
            );
        }
    }
    pub(super) fn clear_goals(&mut self) {
        self.note(ActionNote::ClearGoals, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_life::clear_goals(&mut crate::units::cu_body::game::Game::default(), unit, 0);
        }
    }
    pub(super) fn start_action(&mut self, command: u32) {
        self.note(ActionNote::StartAction, i64::from(command), 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_body::start_action(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                i64::from(command as i32),
            );
        }
    }
    pub(super) fn release_conversion_effect(&mut self) {
        self.note(ActionNote::ReleaseConversionEffect, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_world::release_conversion_effect(&mut crate::units::cu_body::game::Game::default(), unit);
        }
    }
    pub(super) fn update_water_state(&mut self) {
        self.note(ActionNote::UpdateWaterState, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_misc::update_water_state(&mut crate::units::cu_body::game::Game::default(), unit, false);
        }
    }
    pub(super) fn flee_after_calamity(&mut self) {
        self.note(ActionNote::FleeAfterCalamity, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            crate::units::cu_misc::flee_after_calamity(&mut crate::units::cu_body::game::Game::default(), unit, 0);
        }
    }
}

#[cfg(test)]
#[test]
fn local_actions_record_even_when_the_unit_is_gone() {
    use crate::units::goal_obj;
    let mut world = crate::World::new();
    let goal = goal_obj::goal_new_in(&mut world, crate::units::gather::GOAL_GATHER, false, 0);
    goal_obj::goal_set_start_time_in(&mut world, goal, 55);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.complex.mGoalState = crate::ids::GoalId::from_raw(goal);
    unit.complex.mAnimation = 3;
    unit.complex.mCollisionResolutionCount = 3.;
    let mut path = crate::units::waypoints::EeUnitsWaypoints::default();
    path.add([3.; 3], [0.; 3]);
    unit.waypoints = Some(Box::new(path));
    unit.complex.mInitialContactLocation.x = 123.;
    let (key, handle) = world.units_mut().insert(unit, true);
    let mut expected = crate::units::notes::Notes::default();
    expected.action_begin(42);
    world.shared.recording.unit_notes().action_begin(42);
    UnitStep::new(&mut world, handle, true)
        .prepare_goal_action(ActionNote::GoalStep, crate::units::rust_goal::GoalAction::Step);
    UnitStep::new(&mut world, handle, true).start_action_goal();
    assert_eq!(goal_obj::goal_start_time_in(&world, goal), 0);
    assert_eq!(UnitStep::new(&mut world, handle, true).animation_source(), (0, 3));
    assert!(world.units().get(key).unwrap().complex.mIsAnimationPaused);
    UnitStep::new(&mut world, handle, true).finish_path(Some(19));
    UnitStep::new(&mut world, handle, false).finish_path(None);
    let u = world.units().get(key).unwrap();
    assert_eq!(u.complex.mAnimationTime, 19);
    assert_eq!(u.complex.mCollisionResolutionCount, 0.);
    assert!(u.waypoints.as_ref().unwrap().is_empty());
    UnitStep::new(&mut world, handle, true).capture_contact(ActionNote::ContactFollow);
    let u = world.units().get(key).unwrap();
    assert_eq!(u.complex.mInitialContactLocation.x, u.physical_model.location.x());
    let (part, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let head = &mut world.units_mut().get_mut(key).unwrap().complex;
    head.mNextPart = Some(part);
    head.mIsCloaked = true;
    head.mOpacity = 0.5;
    let tail = &mut world.units_mut().get_mut(part).unwrap().complex;
    tail.mIsCloaked = false;
    tail.mOpacity = 0.0;
    UnitStep::new(&mut world, handle, true).begin_space_fade();
    let tail = &world.units().get(part).unwrap().complex;
    assert!(!tail.mIsCloaked);
    assert_eq!(tail.mOpacity, 1.0);
    world.units_mut().remove(key);
    UnitStep::new(&mut world, handle, true)
        .prepare_goal_action(ActionNote::FaceYaw, crate::units::rust_goal::GoalAction::FaceYaw);
    UnitStep::new(&mut world, handle, true).capture_contact(ActionNote::ContactCheckRange);
    UnitStep::new(&mut world, handle, false).start_action_goal();
    for tag in [
        ActionNote::GoalStep,
        ActionNote::GoalStartTime,
        ActionNote::PauseAnimation,
        ActionNote::RandomAnimationTime,
        ActionNote::DropPath,
        ActionNote::ContactFollow,
        ActionNote::CloakChain,
        ActionNote::OpaqueChain,
        ActionNote::FaceYaw,
        ActionNote::ContactCheckRange,
    ] {
        expected.action(tag as i32, 0, 0);
    }
    expected.action_end();
    world.shared.recording.unit_notes().action_end();
    assert_eq!(world.shared.recording.unit_notes().commit(99), expected.commit(99));
}
