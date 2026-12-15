//! Live shot operations. World reads produce owned values before any call that can
//! change the current order, class, physics model or visibility.

use super::shots::{AttackTarget, Flight, IgnitionRoll, Impact};
use crate::combat::world_views::{read_world, stats_in, write_world};
use crate::units::uc_body::UnitEdit;
#[cfg(not(test))]
use crate::units::{
    audio::{self, Playback},
    cu_body,
    rust_goal::GoalAction,
    uc_body,
};
#[cfg(not(test))]
use crate::world::effects::{EffectPlace, EffectRequest, Provider};
use crate::world::{
    game_hooks::GameWorld,
    goal::GoalKind,
    view::{UnitView, WorldView},
};

pub(super) struct Shot<'a> {
    pub owner: Option<&'a dyn GameWorld>,
    #[cfg_attr(test, allow(dead_code))]
    pub capture: crate::combat::cg_query::CaptureScope,
    pub unit: u64,
    pub class: u64,
}

fn attack_target(world: &crate::World, goal: u64) -> u64 {
    match world.goals().kind_state(goal) {
        Some(GoalKind::AttackUnit(a)) => a.target,
        _ => 0,
    }
}

impl Shot<'_> {
    fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.inspect(f),
            None => read_world(f),
        }
    }
    fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.update(f),
            None => write_world(f),
        }
    }
    fn edit_unit(&self, f: impl FnOnce(&mut crate::world::Unit)) {
        self.update(|w| {
            if let Some(id) = super::world_views::unit_id_in(w, self.unit) {
                if let Some(u) = w.units_mut().get_mut(id) {
                    f(u);
                }
            }
        });
    }
    pub(super) fn flight(&self) -> Flight {
        self.inspect(|w| Flight::read(w, self.unit))
    }
    pub(super) fn impact(&self) -> Impact {
        self.inspect(|w| {
            let u = UnitView::from_world_handle(w, self.unit);
            let links = w.unit_classes().by_handle(self.class).map(|c| &c.links);
            Impact {
                effects: w.shared.effects,
                tile_height: u.as_ref().and_then(|u| u.tile_in(w)).map_or(0., |tile| tile.height()),
                position: u.filter(|u| u.is_complex()).map_or([0.; 3], |u| u.location_in(w)),
                splash: links.map_or(0, |l| l.mSplashEffect.raw() as u64),
                death: links.map_or(0, |l| l.mDeathEffect.raw() as u64),
            }
        })
    }
    pub(super) fn place_for_death(&self, [x, y, z]: [f32; 3], ground: bool) {
        use ee_base::math::types::Ge3DPoint;
        self.update(|w| {
            // Project against the published map, which can differ from the map
            // under construction. No callback separates projection from placement.
            let height = if ground {
                let map = WorldView::from_world(w)
                    .and_then(|world| w.map_by_handle(world.rts().get().mMap as usize as u64))
                    .expect("terrain map");
                crate::terrain::ground::ground_point(&map.terrain, &Ge3DPoint::new(x, y, z)).z
            } else {
                z
            };
            UnitEdit::Position(x, y, Some(height)).apply_in(w, self.unit);
        });
    }
    pub(super) fn physics_action(&self, action: u32) {
        self.edit_unit(|u| u.complex.mCurrentPhysicsAction = action);
    }
    pub(super) fn begin_rotting(&self) {
        self.update(|w| {
            let time = w.unit_classes().by_handle(self.class).map_or(0, |c| c.fields.mRottingTime);
            if let Some(id) = super::world_views::unit_id_in(w, self.unit) {
                if let Some(u) = w.units_mut().get_mut(id) {
                    u.complex.mRottingAwayTime = time;
                }
            }
        });
    }
    pub(super) fn has_cargo(&self) -> bool {
        self.inspect(|w| UnitView::from_world_handle(w, self.unit).is_some_and(|u| u.cargo_len() != 0))
    }
    pub(super) fn untint(&self) {
        self.update(|w| {
            let target = attack_target(w, UnitView::from_world_handle(w, self.unit)?.goal_handle());
            if UnitView::from_world_handle(w, target)?.is_complex() {
                UnitEdit::Tinted(false).apply_in(w, target)?;
            }
            Some(())
        });
    }
    pub(super) fn sight(&self) -> f32 {
        self.inspect(|w| {
            let u = UnitView::from_world_handle(w, self.unit)?;
            Some(stats_in(w, &u)?.upgrade().fields.mLineOfSight + u.sight())
        })
        .unwrap_or_default()
    }
    pub(super) fn ignition_roll(&self) -> Option<IgnitionRoll> {
        self.inspect(|w| {
            let set = w
                .shared
                .environment
                .calamities
                .class(crate::tech::calamity_class::ClassKey::Index(0x17))
                .map_or(0, |c| c.unit_set as usize);
            let cx = UnitView::from_world_handle(w, self.unit)?.complex_unit_in(w)?;
            let goal = cx.goal_id()?;
            if i32::from(w.goals().get(goal)?.kind) != super::shots::GOAL_ATTACK_UNIT {
                return None;
            }
            let target = attack_target(w, cx.goal_handle());
            let target_type = UnitView::from_world_handle(w, target)
                .and_then(|t| t.class_in(w))
                .map_or(0, |class| class.unit_type() as u32);
            crate::app::unit_sets::contains_in(w, set, target_type).then(|| w.shared.random.clone())
        })
        // The trace callback may inspect the simulation. Release the arena first.
        .map(|stream| IgnitionRoll::from_draw(stream.generate()))
    }
    pub(super) fn try_fire(&self, roll: IgnitionRoll) {
        use crate::tech::calamity_record::{CastOrder, CastTarget};
        let pending = self.inspect(|w| {
            CastOrder::prepare_from(w, || {
                let power = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
                let chance = w.tech().civ.power(power).map_or(0., |p| p.mChance as f32);
                if !roll.succeeds(chance) {
                    return None;
                }
                let source = crate::units::rec::unit_in(w, self.unit);
                let player = source.and_then(|s| s.rts.mPlayer).and_then(|id| w.player(id)).map_or(0, |p| p.raw_id());
                let goal = source
                    .and_then(|u| u.unit.mComplexUnit)
                    .and_then(|id| w.units().get(id))
                    .and_then(|cx| cx.complex.mGoalState);
                let target = attack_target(w, goal.map_or(0, crate::ids::GoalId::to_raw));
                let tid = crate::units::rec::unit_in(w, target).map_or(0, |t| t.rts.mUnitID);
                Some(CastOrder { class: 0x18, caster: u32::MAX, player, target: CastTarget::Unit(tid) })
            })
        });
        if let Some(order) = pending {
            order.execute();
        }
    }
    pub(super) fn leaves_remains(&self) -> bool {
        self.inspect(|w| {
            w.unit_classes()
                .by_handle(self.class)
                .is_some_and(|c| c.links.mRemainsClass.is_some() && c.fields.mIsProjectile)
                && !WorldView::from_world(w).is_some_and(|world| world.clearing())
                && !w.shared.camera.free()
        })
    }
    pub(super) fn target(&self) -> AttackTarget {
        self.inspect(|w| {
            let goal = UnitView::from_world_handle(w, self.unit).map_or(0, |u| u.goal_handle());
            let target = UnitView::from_world_handle(w, attack_target(w, goal));
            let health = target.as_ref().map_or(0, |u| u.hit_points() as i32);
            let mut out = AttackTarget { goal, health, ..Default::default() };
            if health < 1 {
                let (x, y) = target.map_or((0, 0), |u| u.tile_xy());
                let z = w.map().and_then(|m| m.tile(x, y)).map_or(0., |t| t.height());
                out.tile = [x as f32, y as f32, z];
            } else {
                out.container = target
                    .and_then(|u| u.complex_unit_in(w))
                    .and_then(|u| u.container_id())
                    .and_then(|id| w.units().handle_of(id))
                    .unwrap_or(0);
            }
            out
        })
    }
    pub(super) fn release_population(&self) {
        self.update(|w| {
            let Some(u) = crate::units::rec::unit_in(w, self.unit) else { return };
            let cost = u.unit.mUnitClass.and_then(|id| w.class(id)).map_or(0, |c| c.fields.mWeight);
            if cost > 0 {
                let Some(id) = u.rts.mPlayer else { return };
                if let Some(pl) = w.player_mut(id) {
                    pl.saved.mPopulationCount -= cost;
                }
            }
        })
    }
    pub(super) fn elapsed(&self) -> i32 {
        match self.inspect(|w| WorldView::from_world(w).map_or(0, |world| world.tick_ms() as i32)) {
            0 => 1,
            t => t,
        }
    }
    pub(super) fn position_z(&self) -> f32 {
        self.inspect(|w| {
            let u = UnitView::from_world_handle(w, self.unit).expect("a live unit");
            if u.is_complex() {
                u.location_in(w)[2]
            } else {
                u.tile_in(w).map_or(0., |t| t.height())
            }
        })
    }
    pub(super) fn set_flight(&self, time: i32) {
        self.edit_unit(|u| u.complex.mFlightTime = time);
    }
    pub(super) fn set_cloak(&self, time: i32) {
        self.edit_unit(|u| u.complex.mCloaked = time as u32);
    }
}

#[cfg(not(test))]
impl Shot<'_> {
    fn world_owner(&self) -> &dyn GameWorld {
        self.owner.unwrap_or(&crate::astar::world_view::RegisteredWorld)
    }
    pub(super) fn splash(&self, effects: Provider, effect: u64, [x, y, z]: [f32; 3]) {
        let place = EffectPlace::Placed { at: ee_base::math::types::Ge3DPoint { x, y, z } };
        effects.create(&EffectRequest { graphic_effect: effect, place });
    }
    pub(super) fn death_effect(&self, effects: Provider, effect: u64) {
        crate::units::host_fwd::create_unit_effect(effects, self.unit, effect, false);
    }
    pub(super) fn death_sound(&self) {
        let Some(cue) = self.inspect(|w| {
            let sound = stats_in(w, &UnitView::from_world_handle(w, self.unit)?)?.links().mDeathSound.raw() as u64;
            (sound != 0).then(|| audio::Cue::new(w, sound))
        }) else {
            return;
        };
        let sound = cue.handle;
        let mut at = [0.; 3];
        let [volume, pan, pitch] = &mut at;
        crate::units::uck_dispatch::game::sound_params(
            [self.class, self.unit, sound],
            &mut crate::units::uc_rest::SoundOuts { volume, pan, pitch },
        );
        cue.play(Playback::Spatial(at));
    }
    pub(super) fn set_animation(&self, index: i32) {
        cu_body::set_animation(&mut cu_body::game::Game::default(), self.unit, i64::from(index), -1, false);
    }
    pub(super) fn drop_path(&self) {
        self.edit_unit(|u| {
            u.complex.mCollisionResolutionCount = 0.;
            if let Some(list) = u.waypoints.as_deref_mut() {
                list.clear();
            }
        });
    }
    pub(super) fn unload(&self, x: i32, y: i32) {
        crate::units::cu_cargo::unload_cargo_at_tile(
            &mut cu_body::game::Game::default(),
            self.unit,
            i64::from(x),
            i64::from(y),
            false,
        );
    }
    pub(super) fn kill_cargo(&self) {
        crate::units::cu_cargo::kill_cargo(&mut cu_body::game::Game::default(), self.unit);
    }
    pub(super) fn fire(&self) {
        crate::units::ucn_noted::ee_units_ucn_fire_shot(self.class, self.unit);
    }
    pub(super) fn sight_here(&self, add: bool) {
        crate::units::unit_calls::game::sight_here(self.unit, add);
    }
    pub(super) fn clear_health(&self) {
        crate::units::eu_body::game::set_hit_points(self.unit, 0);
    }
    pub(super) fn start_action(&self, action: i32) {
        cu_body::start_action(&mut cu_body::game::Game::default(), self.unit, i64::from(action));
    }
    pub(super) fn action_changed(&self) {
        crate::units::uck_kinds::game::action_in_scope_in(self.world_owner(), self.capture, self.class, self.unit);
    }
    pub(super) fn create_remains(&self) {
        crate::units::uc_create::create_remains_unit(&mut uc_body::game::Game::default(), self.class, self.unit);
    }
    pub(super) fn retarget(&self, goal: u64, target: u64) {
        crate::units::goal_obj::invoke_in(self.world_owner(), goal, GoalAction::SetTarget, (target, 0));
    }
    pub(super) fn goal_location(&self) -> ([f32; 3], bool) {
        let goal = self.inspect(|w| UnitView::from_world_handle(w, self.unit).map_or(0, |u| u.goal_handle()));
        let mut at = [0.; 3];
        crate::units::goal_calls::goal_point_in(self.world_owner(), GoalAction::Location, goal, 0, &mut at, true);
        (at, self.inspect(|w| crate::units::goal_obj::goal_b1c_in(w, goal)))
    }
    pub(super) fn attack_ground(&self, point: [f32; 3], flag: bool) {
        let goal = crate::units::goal_calls::attack_ground_in(self.world_owner(), flag, point);
        crate::units::goals::set_goal(self.unit, goal, false, 0, &mut crate::units::goals::ScopedGoals(self.owner));
    }
    pub(super) fn base_action(&self) {
        crate::units::upd_entry::UpdateTarget::action_changed(
            self.world_owner(),
            self.unit,
            self.class,
            crate::units::actions::ActionSequence::Base,
        );
    }
    pub(super) fn hide_minimap(&self) {
        use crate::app::minimap::live::{move_unit, Movement};
        move_unit(self.unit, Movement::Hide);
    }
    pub(super) fn step_physics(&self) {
        crate::units::pm::step_of_class(self.class, self.unit);
    }
    pub(super) fn orbitals(&self) {
        crate::units::uc_rest::update_orbitals(&mut uc_body::game::Game::default(), self.unit);
    }
    pub(super) fn effects(&self) {
        crate::units::uck_kinds::game::update_effects(self.class, self.unit);
    }
    pub(super) fn refresh_sound(&self) {
        uc_body::refresh_sound(&mut uc_body::game::Game::default(), self.class, self.unit);
    }
    pub(super) fn update_rotting(&self) {
        crate::units::ucp_people::game::rotting_time(self.unit);
    }
    pub(super) fn opacity(&self, opacity: f32) {
        crate::units::player_rest::game::CloakChange::Opacity(opacity).apply(self.unit);
    }
    pub(super) fn water_plane(&self) {
        let mut m =
            self.inspect(|w| UnitView::from_world_handle(w, self.unit).map_or([[0.0; 4]; 4], |u| u.transform_in(w)));
        m[2][3] = 0.;
        crate::combat::cg_view::cg_set_transformation(self.unit, &ee_base::math::types::GeTransformation { m });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::cg_query::CaptureScope;
    use crate::combat::goal_attack::EeCombatAttackGoal;
    use crate::combat::regions::{regions_order_in, regions_restore_in, EeCombatUnitRegions};
    use crate::ids::{ClassId, GoalId, PlayerId, StatsHandle, UnitId};
    use crate::world::{Player, Unit, UnitClass, UnitClassUpgrade};
    use std::sync::Mutex;

    struct TestOwner(Mutex<crate::World>);

    impl GameWorld for TestOwner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            f(&self.0.try_lock().expect("non-reentrant World read"));
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            f(&mut self.0.try_lock().expect("non-reentrant World write"));
        }
    }

    struct SessionIds {
        shot_id: UnitId,
        target_id: UnitId,
        container_id: UnitId,
        shot_handle: u64,
        target_handle: u64,
        container_handle: u64,
        class_handle: u64,
        goal_id: GoalId,
    }

    fn build_world(seed_offset: i32, has_cargo: bool) -> (TestOwner, SessionIds) {
        let owner = TestOwner(Mutex::new(crate::World::new()));
        let owner_dyn: &dyn GameWorld = &owner;
        let ids = owner_dyn.update(|w| {
            let class_id = ClassId::new(0);
            let remains_id = ClassId::new(1);
            w.unit_classes_mut().assign_slots(2);
            let class_handle = w.unit_classes_mut().alloc_pending();
            let remains_handle = w.unit_classes_mut().alloc_pending();
            w.unit_classes_mut().set_slot(class_id, class_handle);
            w.unit_classes_mut().set_slot(remains_id, remains_handle);
            {
                let mut cls = UnitClass::new();
                cls.fields.mUnitType = 0x2d5;
                cls.fields.mIsProjectile = true;
                cls.fields.mRottingTime = 40 + seed_offset;
                cls.fields.mWeight = 3 + seed_offset;
                cls.links.mSplashEffect =
                    crate::world::unit_class_fields::GraphicEffectHandle::from_raw((100 + seed_offset) as usize);
                cls.links.mDeathEffect =
                    crate::world::unit_class_fields::GraphicEffectHandle::from_raw((200 + seed_offset) as usize);
                cls.links.mRemainsClass = Some(remains_id);
                let slot = w.unit_classes_mut().by_handle_mut(class_handle).unwrap();
                slot.fields = cls.fields;
                slot.links = cls.links;
            }

            let mut stats = UnitClassUpgrade::new(None);
            stats.fields.mLineOfSight = 10.0 + seed_offset as f32;
            let stats_handle = StatsHandle::from_u64(w.register_upgrade(stats));

            let mut player = Box::new(Player::new());
            player.rts.mPlayerID = 1;
            player.saved.mPopulationCount = 50 + seed_offset;
            w.set_player(PlayerId::new(1).unwrap(), player);

            let (shot_id, shot_handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
            let (target_id, target_handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
            let (container_id, container_handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
            let (cargo_id, _) = w.units_mut().insert(Box::new(Unit::new(true)), true);

            let goal_id = w.goals_mut().alloc(super::super::shots::GOAL_ATTACK_UNIT as u8, false, 0);
            w.goals_mut().get_mut(goal_id).unwrap().state =
                GoalKind::AttackUnit(EeCombatAttackGoal { target: target_handle, ..Default::default() });

            {
                let target = w.units_mut().get_mut(target_id).unwrap();
                target.rts.mObjectKind.mValue = 2;
                target.rts.mUnitID = 0x0100_0002;
                target.rts.mIsValid = true;
                target.unit.mHitPoints = 25 + seed_offset;
                target.unit.mComplexUnit = Some(target_id);
                target.complex.mIsTinted = true;
                target.complex.mContainer = Some(container_id);
            }
            {
                let container = w.units_mut().get_mut(container_id).unwrap();
                container.rts.mObjectKind.mValue = 2;
                container.rts.mUnitID = 0x0100_0003;
                container.rts.mIsValid = true;
                container.unit.mComplexUnit = Some(container_id);
            }
            {
                let shot = w.units_mut().get_mut(shot_id).unwrap();
                shot.rts.mObjectKind.mValue = 2;
                shot.rts.mUnitID = 0x0100_0001;
                shot.rts.mIsValid = true;
                shot.rts.mPlayer = PlayerId::new(1);
                shot.rts.mTileX = 4 + seed_offset;
                shot.rts.mTileY = 5;
                shot.unit.mHitPoints = 10 + seed_offset;
                shot.unit.mUnitClass = Some(class_id);
                shot.unit.mStats = stats_handle;
                shot.unit.mComplexUnit = Some(shot_id);
                shot.complex.mGoalState = Some(goal_id);
                shot.complex.mSight = 2.5;
                shot.complex.mFlightTime = 15 + seed_offset;
                shot.complex.mCloaked = 7;
                if has_cargo {
                    shot.complex.mCargo = vec![Some(cargo_id)];
                }
                shot.physical_model.location.m[0][3] = 1.0 + seed_offset as f32;
                shot.physical_model.location.m[1][3] = 2.0 + seed_offset as f32;
                shot.physical_model.location.m[2][3] = 9.0 + seed_offset as f32;
            }

            SessionIds {
                shot_id,
                target_id,
                container_id,
                shot_handle,
                target_handle,
                container_handle,
                class_handle,
                goal_id,
            }
        });
        (owner, ids)
    }

    #[test]
    fn two_independent_worlds_isolate_shots_and_regions_with_identical_ids() {
        let (world_a, a) = build_world(0, true);
        let (world_b, b) = build_world(20, false);

        // Both standalone worlds allocate the exact same generational UnitIds and GoalIds.
        assert_eq!(a.shot_id, b.shot_id);
        assert_eq!(a.target_id, b.target_id);
        assert_eq!(a.container_id, b.container_id);
        assert_eq!(a.goal_id, b.goal_id);

        let owner_a: &dyn GameWorld = &world_a;
        let owner_b: &dyn GameWorld = &world_b;

        let shot_a =
            Shot { owner: Some(owner_a), capture: CaptureScope::default(), unit: a.shot_handle, class: a.class_handle };
        let shot_b =
            Shot { owner: Some(owner_b), capture: CaptureScope::default(), unit: b.shot_handle, class: b.class_handle };

        assert_eq!(shot_a.flight().flight_time, 15);
        assert_eq!(shot_b.flight().flight_time, 35);
        assert_eq!(shot_a.position_z(), 9.0);
        assert_eq!(shot_b.position_z(), 29.0);
        assert_eq!(shot_a.impact().splash, 100);
        assert_eq!(shot_b.impact().splash, 120);
        assert!(shot_a.has_cargo());
        assert!(!shot_b.has_cargo());
        assert_eq!(shot_a.sight(), 12.5);
        assert_eq!(shot_b.sight(), 32.5);
        assert!(shot_a.leaves_remains());
        assert!(shot_b.leaves_remains());
        assert_eq!(shot_a.elapsed(), 1);
        assert_eq!(shot_b.elapsed(), 1);
        assert!(shot_a.ignition_roll().is_none());
        shot_a.try_fire(IgnitionRoll::from_draw(0.99));

        assert_eq!(shot_a.target().container, a.container_handle);
        assert_eq!(shot_b.target().container, b.container_handle);

        // Mutating shot_a must never bleed into world_b (or touch any global fallback world).
        shot_a.set_flight(99);
        shot_a.set_cloak(12);
        shot_a.physics_action(4);
        shot_a.begin_rotting();
        shot_a.place_for_death([3.0, 4.0, 5.5], false);
        shot_a.untint();
        shot_a.release_population();

        assert_eq!(shot_a.flight().flight_time, 99);
        assert_eq!(shot_b.flight().flight_time, 35);
        assert_eq!(shot_a.flight().cloak, 12);
        assert_eq!(shot_b.flight().cloak, 7);
        assert_eq!(shot_a.position_z(), 5.5);
        assert_eq!(shot_b.position_z(), 29.0);

        owner_a.inspect(|w| {
            let u = w.units().get(a.shot_id).unwrap();
            assert_eq!(u.complex.mCurrentPhysicsAction, 4);
            assert_eq!(u.complex.mRottingAwayTime, 40);
            assert!(!w.units().get(a.target_id).unwrap().complex.mIsTinted);
            assert_eq!(w.player(PlayerId::new(1).unwrap()).unwrap().saved.mPopulationCount, 47);
        });
        owner_b.inspect(|w| {
            let u = w.units().get(b.shot_id).unwrap();
            assert_eq!(u.complex.mCurrentPhysicsAction, 0);
            assert_eq!(u.complex.mRottingAwayTime, 0);
            assert!(w.units().get(b.target_id).unwrap().complex.mIsTinted);
            assert_eq!(w.player(PlayerId::new(1).unwrap()).unwrap().saved.mPopulationCount, 70);
        });

        // Region save/restore resolves unit IDs against the explicit World passed to `*_in`.
        let mut reg_a = EeCombatUnitRegions::new(1, 4);
        reg_a.add(0, 0, a.shot_handle);
        reg_a.add(0, 0, a.target_handle);
        let mut reg_b = EeCombatUnitRegions::new(1, 4);
        reg_b.add(0, 0, b.target_handle);
        reg_b.add(0, 0, b.shot_handle);
        assert_eq!(owner_a.inspect(|w| regions_order_in(w, Some(&reg_a))), [1, 0, 2, 0x0100_0001, 0x0100_0002]);
        assert_eq!(owner_b.inspect(|w| regions_order_in(w, Some(&reg_b))), [1, 0, 2, 0x0100_0002, 0x0100_0001]);
        assert_eq!(owner_a.inspect(|w| regions_restore_in(w, Some(&mut reg_a), 0, &[0x0100_0002, 0x0100_0001])), 1);
        assert_eq!(reg_a.region(0, 0).unwrap(), &[a.target_handle, a.shot_handle]);
        assert_eq!(reg_b.region(0, 0).unwrap(), &[b.target_handle, b.shot_handle]);

        // Nested non-default CaptureScope shots also preserve explicit world ownership.
        let (outer_scope, outer) = CaptureScope::default().shot(true);
        assert!(outer);
        let (nested_scope, nested_outer) = outer_scope.shot(true);
        assert!(!nested_outer);
        assert!(nested_scope != CaptureScope::default());
        let nested_a = Shot { owner: Some(owner_a), capture: nested_scope, unit: a.shot_handle, class: a.class_handle };
        let nested_b = Shot { owner: Some(owner_b), capture: nested_scope, unit: b.shot_handle, class: b.class_handle };
        nested_a.set_flight(77);
        assert_eq!(nested_a.flight().flight_time, 77);
        assert_eq!(nested_b.flight().flight_time, 35);
    }
}
