use super::*;
use crate::scenario::host::ScenarioRead;
use crate::scenario::lists::ScenarioElementKind;

#[test]
fn construct_makes_one_entry_of_each_kind_and_destroy_frees_them() {
    let mut s = ScenarioStore::new();
    let t = s.new_element(ScenarioElementKind::Triggers);
    let tr = s.trigger(t);
    assert!(tr.mName.bytes_vec().is_empty() && tr.mFields.mIsOn && !tr.mFields.mHasFired && tr.mFields.mID == 0);
    for k in [Conditions, Effects] {
        assert_eq!(s.entry_count(t, k), 1);
        assert_eq!(s.trigger_entry(t, k, 0), EeScenarioEntry::default());
    }
    let c = tr.mConditions.items[0];
    let e = tr.mEffects.items[0];
    s.remove_element(t);
    assert!(s.cond_entry(c).is_none() && s.eff_entry(e).is_none());
}

#[test]
fn an_operator_on_the_last_entry_appends_one_and_deleting_the_last_ends_the_chain() {
    let mut s = ScenarioStore::new();
    let t = s.new_element(ScenarioElementKind::Triggers);
    s.trigger_entries(t).set_operator(Conditions, 0, 1);
    s.trigger_entries(t).set_condition(1, true, 7);
    s.trigger_entries(t).set_operator(Conditions, 1, 2);
    s.trigger_entries(t).set_operator(Conditions, 2, 0);
    assert_eq!(s.entry_count(t, Conditions), 3);
    assert_eq!(s.trigger_entry(t, Conditions, 1), EeScenarioEntry { first: 1, value: 7, op: 2 });
    let tail = s.trigger(t).mConditions.items[2];
    s.trigger_entries(t).delete(Conditions, 2);
    assert!(s.cond_entry(tail).is_none());
    assert_eq!(s.trigger_entry(t, Conditions, 1).op, 0);
    s.trigger_entries(t).delete(Conditions, 0);
    assert_eq!(s.trigger_entry(t, Conditions, 0), EeScenarioEntry { first: 1, value: 7, op: 0 });
    assert!(s.trigger(t).mEffects.items.get(1).is_none());
    s.remove_element(t);
}

#[test]
fn copy_takes_texts_entries_and_numbers_but_the_start_time() {
    let mut s = ScenarioStore::new();
    let t = s.new_element(ScenarioElementKind::Triggers);
    let from = s.new_element(ScenarioElementKind::Triggers);
    s.trigger_entries(from).set_effect(0, 30, 4);
    s.trigger_entries(from).set_operator(Effects, 0, 1);
    s.trigger_entries(from).set_effect(1, 0, 5);
    s.trigger_entries(t).set_operator(Conditions, 0, 1);
    s.trigger_entries(t).set_operator(Conditions, 1, 1);
    s.trigger_mut(t).mFields.mConditionStartTime = 21;
    let first = s.trigger(t).mConditions.items[0];
    let src = s.trigger_mut(from);
    src.mName.assign_str("src");
    src.mText.assign_str("txt");
    src.mFields = super::super::fields::EeScenarioTriggerFields {
        mConditionDuration: 6,
        mConditionStartTime: 77,
        mID: 3,
        mIsOn: false,
        mHasFired: true,
        mIsLooping: true,
        mIsInCinematic: true,
    };
    s.copy_trigger(t, from);
    let tr = s.trigger(t);
    assert_eq!(tr.mName.bytes_vec(), b"src");
    assert_eq!(tr.mText.bytes_vec(), b"txt");
    assert_eq!(tr.mConditions.items, [first]);
    assert_eq!(s.trigger_entry(t, Conditions, 0), EeScenarioEntry::default());
    assert_eq!(s.trigger_entry(t, Effects, 0), EeScenarioEntry { first: 30, op: 1, value: 4 });
    assert_eq!(s.trigger_entry(t, Effects, 1), EeScenarioEntry { first: 0, op: 0, value: 5 });
    let f = tr.mFields;
    assert_eq!((f.mConditionDuration, f.mConditionStartTime, f.mID), (6, 21, 3));
    assert_eq!((f.mIsOn, f.mHasFired, f.mIsLooping, f.mIsInCinematic), (false, true, true, true));
    s.remove_element(t);
    s.remove_element(from);
}

#[test]
fn entry_wire_values_keep_signed_operator_and_full_delay() {
    let mut s = ScenarioStore::new();
    let t = s.new_element(ScenarioElementKind::Triggers);
    let entry = EeScenarioEntry { first: u32::MAX, op: -2, value: 9 };
    s.trigger_entries(t).put(Conditions, 0, entry);
    s.trigger_entries(t).put(Effects, 0, entry);
    assert_eq!(s.trigger_entry(t, Conditions, 0), EeScenarioEntry { first: 1, ..entry });
    assert_eq!(s.trigger_entry(t, Effects, 0), entry);
    s.remove_element(t);
}

#[test]
fn evaluate_snapshots_entries_before_callbacks_then_commits_state() {
    struct Reader(ScenarioElementId);
    impl Host for Reader {
        fn read(&mut self, op: ScenarioRead) -> i64 {
            assert!(matches!(op, ScenarioRead::Condition(0)));
            crate::scenario::world_views::write_world(|world| {
                let s = world.scenario_mut();
                assert!(!s.trigger(self.0).mFields.mHasFired);
                s.trigger_entries(self.0).set_effect(0, 0, 99);
            });
            1
        }
    }
    let t = store::new_element(ScenarioElementKind::Triggers);
    crate::scenario::world_views::write_world(|world| {
        let s = world.scenario_mut();
        s.trigger_mut(t).mFields.mIsInCinematic = true;
        s.trigger_entries(t).set_effect(0, 2, 8);
    });
    let timed = evaluate(crate::scenario::world_views::fixture_scene(None).owner(), &mut Reader(t), t, 10., || true);
    assert_eq!(timed, [trigger::EeScenarioTimedEffect { effect: 8, time: 2010 }]);
    crate::scenario::world_views::read_world(|world| {
        let s = world.scenario();
        assert!(s.trigger(t).mFields.mHasFired);
        assert_eq!(s.trigger_entry(t, Effects, 0).value, 99);
    });
    assert!(evaluate(crate::scenario::world_views::fixture_scene(None).owner(), &mut Reader(t), t, 10., || false)
        .is_empty());
    store::remove_element(t);
}

#[test]
fn two_independent_worlds_isolate_identical_scenario_ids_and_reentrant_callbacks() {
    use crate::scenario::lists::{names_in, NameList};
    use crate::scenario::objeval::{self, ObjectTable};
    use crate::scenario::store::during_load_for;
    use crate::world::game_hooks::GameWorld;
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

    struct ReentrantHost<'a> {
        owner: &'a dyn GameWorld,
        trigger: ScenarioElementId,
        object: ScenarioElementId,
        rewritten_effect: u32,
        units: Vec<i32>,
    }

    impl Host for ReentrantHost<'_> {
        fn object_unit(&mut self, _: i32) -> Option<crate::scenario::host::ObjectUnit> {
            Some(crate::scenario::host::ObjectUnit { alive: true, complex: true, ..Default::default() })
        }

        fn read(&mut self, op: ScenarioRead) -> i64 {
            match op {
                ScenarioRead::Condition(0) => {
                    // Re-enter the same world mid-trigger-evaluation (as Pacific scenario
                    // callbacks do) without tripping a nested borrow or touching the other world.
                    self.owner.update(|world| {
                        let s = world.scenario_mut();
                        assert!(!s.trigger(self.trigger).mFields.mHasFired);
                        s.trigger_entries(self.trigger).set_effect(0, 0, self.rewritten_effect);
                    });
                    1
                }
                ScenarioRead::ContextUnitCount => self.units.len() as i64,
                ScenarioRead::ContextUnitAt(i) => i64::from(self.units[i as usize]),
                _ => 0,
            }
        }

        fn rebuild_player_units(
            &mut self,
            _players: &[i32],
            _filter: &crate::scenario::object::EeScenarioObjectFilter,
        ) {
            // Re-enter the same world mid-object-evaluation and mutate the object's fields.
            self.owner.update(|world| {
                let obj = world.scenario_mut().element_mut(self.object).unwrap().as_object_mut().unwrap();
                obj.mFields.mMaxCount = 1;
            });
            self.units = vec![101, 202];
        }

        fn edit_object(&mut self, edit: objeval::ObjectEdit) {
            match edit {
                objeval::ObjectEdit::Clear => self.units.clear(),
                objeval::ObjectEdit::Truncate(n) => self.units.truncate(n),
                _ => {}
            }
        }
    }

    let cell_a = TestOwner(Mutex::new(crate::World::new()));
    let cell_b = TestOwner(Mutex::new(crate::World::new()));
    let world_a: &dyn GameWorld = &cell_a;
    let world_b: &dyn GameWorld = &cell_b;

    let setup = |owner: &dyn GameWorld, trig_name: &str, obj_name: &str, delay: u32, effect_id: u32| {
        owner.update(|w| {
            let s = w.scenario_mut();
            let mgr = s.new_manager();
            let trig = s.new_element(ScenarioElementKind::Triggers);
            let obj = s.new_element(ScenarioElementKind::Objects);
            let cond = s.new_element(ScenarioElementKind::Conditions);
            s.trigger_mut(trig).mName.assign_str(trig_name);
            s.trigger_mut(trig).mFields.mIsInCinematic = true;
            s.trigger_entries(trig).set_effect(0, delay, effect_id);
            {
                let o = s.element_mut(obj).unwrap().as_object_mut().unwrap();
                o.mName.assign_str(obj_name);
                o.mFields.mIsSelectOnMap = false;
                o.mFields.mIsDynamic = true;
                o.mFields.mMaxCount = 2;
            }
            {
                let c = s.element_mut(cond).unwrap().as_condition_mut().unwrap();
                c.mFields.mType = 1;
                c.mFields.mObjectIndex = 0;
            }
            let m = s.manager_mut(mgr).unwrap();
            m.lists.list_mut(ScenarioElementKind::Triggers).push(trig);
            m.lists.list_mut(ScenarioElementKind::Objects).push(obj);
            m.lists.list_mut(ScenarioElementKind::Conditions).push(cond);
            (mgr, trig, obj, cond)
        })
    };

    let (mgr_a, trig_a, obj_a, cond_a) = setup(world_a, "MeatGrinder", "CarrierA", 2, 11);
    let (mgr_b, trig_b, obj_b, cond_b) = setup(world_b, "CarrierStrike", "CarrierB", 5, 22);

    // Identical generational IDs in both worlds.
    assert_eq!((mgr_a, trig_a, obj_a, cond_a), (mgr_b, trig_b, obj_b, cond_b));

    // Scoped loading flag on world_a never touches world_b or the global fallback world.
    during_load_for(world_a, true, || {
        assert!(world_a.inspect(|w| w.scenario().loading_scenario()));
        assert!(!world_b.inspect(|w| w.scenario().loading_scenario()));
        assert!(!crate::scenario::world_views::read_world(|w| w.scenario().loading_scenario()));
    });
    assert!(!world_a.inspect(|w| w.scenario().loading_scenario()));

    // Name resolution stays isolated across identical manager/element IDs.
    assert_eq!(world_a.update(|w| names_in(w.scenario_mut(), mgr_a, NameList::Triggers)), [b"MeatGrinder".to_vec()]);
    assert_eq!(world_b.update(|w| names_in(w.scenario_mut(), mgr_b, NameList::Triggers)), [b"CarrierStrike".to_vec()]);
    assert_eq!(
        world_a.update(|w| names_in(w.scenario_mut(), mgr_a, NameList::Conditions)),
        [b"<CarrierA Exists>".to_vec()],
    );
    assert_eq!(
        world_b.update(|w| names_in(w.scenario_mut(), mgr_b, NameList::Conditions)),
        [b"<CarrierB Exists>".to_vec()],
    );

    // Re-entrant object evaluation on world_a updates mMaxCount -> 1 and truncates only world_a's list.
    let mut obj_table_a = ObjectTable {
        owner: world_a,
        host: ReentrantHost { owner: world_a, trigger: trig_a, object: obj_a, rewritten_effect: 77, units: Vec::new() },
        object: obj_a,
    };
    assert!(objeval::evaluate(&mut obj_table_a, false));
    assert_eq!(obj_table_a.host.units, [101]);
    assert_eq!(world_b.inspect(|w| w.scenario().element(obj_b).unwrap().as_object().unwrap().mFields.mMaxCount), 2,);

    // Interleaved re-entrant trigger evaluation across world_a and world_b.
    let timed_a = evaluate(
        world_a,
        &mut ReentrantHost { owner: world_a, trigger: trig_a, object: obj_a, rewritten_effect: 77, units: Vec::new() },
        trig_a,
        10.0,
        || true,
    );
    assert_eq!(timed_a, [trigger::EeScenarioTimedEffect { effect: 11, time: 2010 }]);

    // world_b's identical trigger ID has NOT fired yet and still holds its own effect (22).
    world_b.inspect(|w| {
        assert!(!w.scenario().trigger(trig_b).mFields.mHasFired);
        assert_eq!(w.scenario().trigger_entry(trig_b, Effects, 0).value, 22);
    });

    let timed_b = evaluate(
        world_b,
        &mut ReentrantHost { owner: world_b, trigger: trig_b, object: obj_b, rewritten_effect: 88, units: Vec::new() },
        trig_b,
        20.0,
        || true,
    );
    assert_eq!(timed_b, [trigger::EeScenarioTimedEffect { effect: 22, time: 5020 }]);

    world_a.inspect(|w| {
        assert!(w.scenario().trigger(trig_a).mFields.mHasFired);
        assert_eq!(w.scenario().trigger_entry(trig_a, Effects, 0).value, 77);
    });
    world_b.inspect(|w| {
        assert!(w.scenario().trigger(trig_b).mFields.mHasFired);
        assert_eq!(w.scenario().trigger_entry(trig_b, Effects, 0).value, 88);
    });
}
