//! Scenario effects that act on a unit by its runtime ID.

use super::effect_types::AttributeChange;
pub trait UnitEffects {
    fn clear_goals(&mut self, id: u32, queue: u32);
    fn clear_queue(&mut self, id: u32, queue: u32);
    fn unit_action(&mut self, id: u32, action: i32);
    fn set_deletable(&mut self, id: u32, value: bool);
    fn set_disabled(&mut self, id: u32, value: bool);
    fn set_commandable(&mut self, id: u32, value: bool);
    fn apply_unit_goal(&mut self, id: u32);
    fn kill_unit(&mut self, id: u32, kill: bool);
    fn convert_unit(&mut self, id: u32, player: i32);
    fn needs_turn(&mut self, id: u32, yaw: f32) -> bool;
    fn turn_now(&mut self, id: u32, yaw: f32);
    fn turn_goal(&mut self, id: u32, yaw: f32);
    fn rename_unit(&mut self, id: u32);
    fn rename_class(&mut self, player: i32, class: u32);
    fn refresh_panel(&mut self);
    fn explore(&mut self, id: u32);
    fn set_lock(&mut self, id: u32, locked: bool);
    fn patrol_town(&mut self, id: u32);
    fn change_behavior(&mut self, id: u32, index: usize);
    fn change_unit_attribute(&mut self, id: Option<u32>, change: AttributeChange);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> UnitEffects for T {
    fn clear_goals(&mut self, id: u32, queue: u32) {
        self.record(Trace::ClearGoals, &[i64::from(id), i64::from(queue)]);
    }
    fn clear_queue(&mut self, id: u32, queue: u32) {
        self.record(Trace::ClearQueue, &[i64::from(id), i64::from(queue)]);
    }
    fn unit_action(&mut self, id: u32, action: i32) {
        self.record(Trace::Action, &[i64::from(id), i64::from(action)]);
    }
    fn set_deletable(&mut self, id: u32, value: bool) {
        self.record(Trace::SetDeletable, &[i64::from(id), i64::from(value)]);
    }
    fn set_disabled(&mut self, id: u32, value: bool) {
        self.record(Trace::SetDisabled, &[i64::from(id), i64::from(value)]);
    }
    fn set_commandable(&mut self, id: u32, value: bool) {
        self.record(Trace::SetCommandable, &[i64::from(id), i64::from(value)]);
    }
    fn apply_unit_goal(&mut self, id: u32) {
        self.record(Trace::UnitSetGoal, &[i64::from(id)]);
    }
    fn kill_unit(&mut self, id: u32, kill: bool) {
        self.record(Trace::Kill, &[i64::from(id), i64::from(kill)]);
    }
    fn convert_unit(&mut self, id: u32, player: i32) {
        self.record(Trace::Convert, &[i64::from(id), i64::from(player)]);
    }
    fn needs_turn(&mut self, id: u32, yaw: f32) -> bool {
        self.record(Trace::FaceTest, &[i64::from(id), i64::from(yaw.to_bits())]) != 0
    }
    fn turn_now(&mut self, id: u32, yaw: f32) {
        self.record(Trace::FaceSet, &[i64::from(id), i64::from(yaw.to_bits())]);
    }
    fn turn_goal(&mut self, id: u32, yaw: f32) {
        self.record(Trace::FaceGoal, &[i64::from(id), i64::from(yaw.to_bits())]);
    }
    fn rename_unit(&mut self, id: u32) {
        self.record(Trace::RenameUnit, &[i64::from(id)]);
    }
    fn rename_class(&mut self, player: i32, class: u32) {
        self.record(Trace::RenameClass, &[i64::from(player), i64::from(class)]);
    }
    fn refresh_panel(&mut self) {
        self.record(Trace::RefreshPanel, &[]);
    }
    fn explore(&mut self, id: u32) {
        self.record(Trace::StanceExplore, &[i64::from(id)]);
    }
    fn set_lock(&mut self, id: u32, locked: bool) {
        self.record(Trace::Lock, &[i64::from(id), i64::from(locked)]);
    }
    fn patrol_town(&mut self, id: u32) {
        self.record(Trace::StanceTownPatrol, &[i64::from(id)]);
    }
    fn change_behavior(&mut self, id: u32, index: usize) {
        self.record(Trace::Behavior, &[i64::from(id), index as i64]);
    }
    fn change_unit_attribute(&mut self, id: Option<u32>, change: AttributeChange) {
        let AttributeChange { attribute, percent, amount, mode } = change;
        self.record(
            Trace::ChangeUnit,
            &[id.map_or(-1, i64::from), i64::from(attribute), i64::from(percent), i64::from(amount), i64::from(mode)],
        );
    }
}

/// A gate lock affects its root, second part and fourth part. These part
/// names follow GetSecondPart/GetFourthPart, counting back from the last
/// linked part. No game callbacks occur while walking the links.
fn set_part_locks(units: &mut crate::world::unit::Units, gate: crate::ids::UnitId, locked: bool) {
    let mut last = gate;
    while let Some(next) = units.get(last).and_then(|u| u.complex.mNextPart).filter(|&id| units.get(id).is_some()) {
        last = next;
    }
    let previous = |id| units.get(id).and_then(|u| u.complex.mPreviousPart);
    let fourth = previous(last).and_then(previous);
    let second = fourth.and_then(previous);
    for id in [Some(gate), second, fourth].into_iter().flatten() {
        if let Some(u) = units.get_mut(id) {
            if u.complex.mIsLocked != locked {
                u.complex.mIsLocked = locked;
            }
        }
    }
}

#[cfg(test)]
#[test]
fn gate_lock_resolves_parts_from_the_end_and_ignores_a_stale_tail() {
    use crate::world::unit::{Unit, Units};
    let mut units = Units::new();
    let ids: [_; 6] = std::array::from_fn(|_| units.insert(Box::new(Unit::new(true)), false).0);
    for pair in ids.windows(2) {
        units.get_mut(pair[0]).unwrap().complex.mNextPart = Some(pair[1]);
        units.get_mut(pair[1]).unwrap().complex.mPreviousPart = Some(pair[0]);
    }
    units.remove(ids[5]).unwrap();
    let replacement = units.insert(Box::new(Unit::new(true)), false).0;
    set_part_locks(&mut units, ids[0], true);
    let live = [ids[0], ids[1], ids[2], ids[3], ids[4], replacement];
    assert_eq!(live.map(|id| units.get(id).unwrap().complex.mIsLocked), [true, true, true, false, false, false]);
    set_part_locks(&mut units, ids[0], false);
    assert!(live.into_iter().all(|id| !units.get(id).unwrap().complex.mIsLocked));
}

#[cfg(not(test))]
mod live {
    use super::{AttributeChange, UnitEffects};
    use crate::scenario::{entry::ScenarioGame, host::EeScenarioHost, world_views::ScenarioUnit::PlayerBucket};
    use crate::units::{cu_body::game::Game, cu_misc};

    use crate::scenario::{
        group_orders::{clear_group_goal, plan_group, GroupOrders},
        world_views,
    };
    use crate::units::{group_host, group_obj, rec};
    use ee_base::math::types::Ge3DPoint;

    fn stance_group<G: ScenarioGame>(host: &mut EeScenarioHost<'_, G>, id: u32) {
        let owner = || {
            host.scene.complex(PlayerBucket(id), |w, _, u| rec::player_handle_in(w, u.rts.mPlayer)).unwrap_or_default()
        };
        let group = group_obj::new(&mut group_host::GameGroups, crate::world::group::GroupKind::Active, owner(), 0);
        host.ctx.run_state_mut().expect("effect run").mGroup = group;
        group_obj::add_member(&mut group_host::GameGroups, group, host.scene.complex_unit(id), true);
        group_host::with_lists(owner(), |lists| lists.pending.push(group as u64));
        host.group_keep_mobile();
    }

    fn rename<G: ScenarioGame>(host: &mut EeScenarioHost<'_, G>, stats: impl FnOnce(&crate::World) -> Option<u64>) {
        let Some(head) = host.ctx.run_mut() else { return };
        let Some(eid) = crate::ids::ScenarioElementId::from_raw(head.ctx.effect as usize as u64) else { return };
        host.scene.owner().update(|world| {
            let Some(name) = world.scenario().element(eid).and_then(|e| e.as_effect()).map(|e| e.mNewName.clone())
            else {
                return;
            };
            if let Some(upgrade) = stats(world).and_then(|s| world.upgrade_mut(s)) {
                upgrade.name_mut().assign(&name);
            }
        });
    }

    impl<G: ScenarioGame> UnitEffects for EeScenarioHost<'_, G> {
        fn clear_goals(&mut self, id: u32, queue: u32) {
            crate::units::cu_life::clear_goals(&mut Game::default(), self.scene.complex_unit(id), queue.into());
        }
        fn clear_queue(&mut self, id: u32, queue: u32) {
            cu_misc::clear_goal_queue(&mut Game::default(), self.scene.complex_unit(id), queue.into());
        }
        fn unit_action(&mut self, id: u32, action: i32) {
            crate::units::cu_body::start_action(&mut Game::default(), self.scene.complex_unit(id), action.into());
            // Starting an action may change the unit or class. Re-resolve both before notification.
            let (unit, class) = self
                .scene
                .complex(PlayerBucket(id), |world, handle, u| {
                    (
                        handle,
                        u.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, crate::world::UnitClass::as_handle),
                    )
                })
                .unwrap_or_default();
            crate::units::uck_kinds::game::action_for_owner(self.scene.owner(), class, unit);
        }
        fn set_deletable(&mut self, id: u32, value: bool) {
            self.scene.edit_complex(PlayerBucket(id), |unit| unit.complex.mIsDeletable = value);
        }
        fn set_disabled(&mut self, id: u32, value: bool) {
            cu_misc::set_disabled(&mut Game::default(), self.scene.complex_unit(id), value, 0);
        }
        fn set_commandable(&mut self, id: u32, value: bool) {
            self.scene.edit_complex(PlayerBucket(id), |unit| unit.complex.mIsCommandable = value);
        }
        fn apply_unit_goal(&mut self, id: u32) {
            crate::units::goals::ee_units_unit_set_goal(
                self.scene.complex_unit(id),
                self.ctx.run_state_mut().expect("effect run").mUnitGoal,
                false,
                0,
            );
        }
        fn kill_unit(&mut self, id: u32, kill: bool) {
            super::kill_and_remove(self.scene.owner(), self.scene.saved_unit(id as i32, |_, unit| unit), |unit| {
                crate::units::unit_calls::game::kill(unit, kill, false, false)
            });
        }
        fn convert_unit(&mut self, id: u32, player: i32) {
            if self.ctx.run_mut().is_some() {
                crate::units::uu_body::game::convert(
                    self.scene.saved_unit(id as i32, |_, unit| unit),
                    player.into(),
                    false,
                    G::unit_action,
                );
            }
        }
        fn needs_turn(&mut self, id: u32, yaw: f32) -> bool {
            super::needs_turn(self.scene.saved_unit(id as i32, world_views::unit_transform), yaw)
        }
        fn turn_now(&mut self, id: u32, yaw: f32) {
            let state = self.ctx.run_state_mut().expect("effect run");
            if let Some(transform) = self.scene.saved_unit(id as i32, world_views::unit_transform) {
                state.mFace = transform;
            }
            state.mFace.set_orientation(ee_base::math::transform::RotationOrder::Ypr, yaw, 0., 0.);
            crate::units::u12a_small::game::ee_units_cu_set_transformation(
                self.scene.complex_unit(id),
                &state.mFace.m,
                true,
            );
            let m = &state.mFace.m;
            let point = Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
            crate::units::cu_more::place_on_ground(
                &mut Game::default(),
                self.scene.complex_unit(id),
                [point.x, point.y, point.z],
            );
        }
        fn turn_goal(&mut self, id: u32, yaw: f32) {
            self.clear_goals(id, 0);
            if let Some(loc) = self.scene.complex(PlayerBucket(id), |_, _, u| u.physical_model.location) {
                self.ctx.run_state_mut().expect("effect run").mUnitGoal =
                    crate::units::goal_calls::ee_units_goal_new_location(
                        true,
                        loc.m[0][3],
                        loc.m[1][3],
                        loc.m[2][3],
                        true,
                        true,
                        yaw,
                        false,
                        0,
                    );
            }
            self.apply_unit_goal(id);
            self.unit_action(id, crate::units::group::EE_ACTION_PREPARE_TO_MOVE);
        }
        fn rename_unit(&mut self, id: u32) {
            rename(self, |world| {
                let (_, u) = rec::UnitKey::PlayerBucket(id).resolve(world)?;
                Some(crate::ids::StatsHandle::opt_u64(u.unit.mStats))
            });
        }
        fn rename_class(&mut self, player: i32, class: u32) {
            let scene = self.scene;
            rename(self, |world| {
                let owner = scene.player(player as usize)?;
                let id = crate::ids::ClassId::new(u16::try_from(class).ok()?);
                let kind = world.class(id)?.fields.mUnitType;
                world.player_by_handle(owner)?.objects.upgrades.get(kind as usize).copied()
            });
        }
        fn refresh_panel(&mut self) {
            if G::has_main_form() {
                G::refresh_group();
            }
        }
        fn explore(&mut self, id: u32) {
            stance_group(self, id);
            let state = self.ctx.run_state_mut().expect("effect run");
            clear_group_goal(state);
            state.mGroupGoal = crate::units::goal_calls::explore(true);
            plan_group::<G>(state, crate::units::group::EE_ACTION_FIND_UNEXPLORED_AREA);
        }
        fn set_lock(&mut self, id: u32, locked: bool) {
            self.scene.owner().update(|world| {
                if let Some((_, gate)) = PlayerBucket(id).complex_in(world) {
                    super::set_part_locks(world.units_mut(), gate, locked);
                }
            });
        }
        fn patrol_town(&mut self, id: u32) {
            let town = crate::units::cu_world::find_nearest_town(&mut Game::default(), self.scene.complex_unit(id));
            if town == 0 {
                return;
            }
            // Scenario actions use the saved unit's complex part, even if its
            // RTS id is shadowed in the command registry during a reload.
            let Some((patrol, target)) = self.scene.saved_unit(id as i32, |world, handle| {
                let patrol = world.towns().get(town)?.town.mPatrolGroup?;
                let tile = world
                    .units()
                    .get_by_handle(handle)
                    .and_then(|unit| unit.unit.mComplexUnit)
                    .and_then(|cid| world.units().get(cid))
                    .map(|u| [u.rts.mTileX, u.rts.mTileY])
                    .unwrap_or_default();
                let route = world.patrol_groups().get(patrol)?;
                Some((patrol, route.closest(world.units(), tile)))
            }) else {
                return;
            };
            if target == 0 {
                return;
            }
            stance_group(self, id);
            let state = self.ctx.run_state_mut().expect("effect run");
            state.mGroupGoal = crate::units::goal_calls::patrol(true, patrol.to_raw(), target);
            clear_group_goal(state);
            plan_group::<G>(state, crate::units::group::EE_ACTION_MOVE_TO_NEXT_PATROL_POINT);
        }
        fn change_behavior(&mut self, id: u32, index: usize) {
            if self.ctx.run_mut().is_none() {
                return;
            }
            let behavior = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, index);
            self.scene.edit_complex(PlayerBucket(id), |u| {
                if crate::world::unit_fields::behavior_ptr(u.complex.mBehavior).cast::<std::ffi::c_void>()
                    != behavior.cast_const()
                {
                    u.complex.mBehavior = crate::world::unit_fields::behavior_id_from_index(index);
                }
            });
        }
        fn change_unit_attribute(&mut self, id: Option<u32>, change: AttributeChange) {
            if self.scene.view.is_none() {
                return;
            }
            crate::scenario::entry::ee_scenario_en_change_unit::<G>(
                self.scene,
                id.map_or(0, |id| self.scene.saved_unit(id as i32, |_, unit| unit)),
                change,
                0,
                false,
            );
        }
    }
}

/// The kill callback can unlink the unit. Inspect the same handle afterwards,
/// even when resolving its runtime ID again would now return a different unit.
fn kill_and_remove(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, kill: impl FnOnce(u64)) {
    use crate::units::player_units::{queue_kill_in, Roster};
    kill(unit);
    owner.update(|world| {
        let Some(held) = world.units().get_by_handle(unit) else { return };
        if held.rts.mTileNode.is_none() {
            queue_kill_in(world, Roster::OwnerOf(unit), unit, false);
        }
    });
}

fn needs_turn(transform: Option<ee_base::math::types::GeTransformation>, yaw: f32) -> bool {
    use ee_base::math::um::um_arctan2;
    let heading = transform.map_or_else(|| um_arctan2(0., 0.), |t| um_arctan2(t.m[1][0], t.m[0][0]));
    const ONE_DEGREE: f32 = 0.017_453_292;
    (yaw - heading).abs() >= ONE_DEGREE
}

#[test]
fn facing_compares_the_heading_within_one_degree() {
    use ee_base::math::{types::GeTransformation, um::um_arctan2};
    let mut t = GeTransformation::IDENTITY;
    t.m[1][0] = 2.;
    let heading = um_arctan2(2., 1.);
    assert!(!needs_turn(Some(t), heading + 0.01));
    assert!(needs_turn(Some(t), heading + 0.1));
    assert!(!needs_turn(None, um_arctan2(0., 0.)));
}

#[test]
fn kill_checks_the_held_unit_after_the_callback_and_only_removes_it_off_map() {
    use super::world_views::{write_world, ScenarioContext};
    use std::panic::Location;
    struct Fixture;
    impl crate::world::game_hooks::GameWorld for Fixture {
        fn read(&self, _: &'static Location<'static>, _: &mut dyn FnMut(&crate::World)) {
            unreachable!()
        }
        fn write(&self, _: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            write_world(f);
        }
    }
    let scene = ScenarioContext { owner: Some(&Fixture), ..Default::default() };

    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    let slot = crate::ids::PlayerId::new(2).unwrap();
    let (id, held) = write_world(|world| {
        let mut owner = Box::new(crate::world::Player::new());
        owner.lists = Some(Box::<EeUnitsPlayerLists>::default());
        world.set_player(slot, owner);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mPlayer = Some(slot);
        unit.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(1);
        world.units_mut().insert(unit, false)
    });
    kill_and_remove(scene.owner(), held, |_| {});
    kill_and_remove(scene.owner(), held, |current| {
        assert_eq!(current, held);
        write_world(|world| {
            let unit = world.units_mut().get_mut(id).unwrap();
            assert!(!unit.rts.mIsQueuedForDelete);
            unit.rts.mTileNode = None;
        });
    });
    kill_and_remove(scene.owner(), held, |_| {
        write_world(|world| {
            world.units_mut().remove(id).unwrap();
        });
    });
    write_world(|world| {
        assert_eq!(world.player(slot).unwrap().lists.as_deref().unwrap()[PlayerList::Killed], [held]);
        world.take_player(slot);
    });
}
