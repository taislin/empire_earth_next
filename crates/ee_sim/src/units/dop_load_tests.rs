use super::*;
use crate::units::save_prim::Primitive;
use crate::world::Unit;

#[derive(Default)]
struct File {
    data: std::collections::VecDeque<i64>,
    floats: std::collections::VecDeque<f32>,
    turrets: Vec<f32>,
    registered: Vec<EeUnitsLiveState>,
    unit: Option<Box<Unit>>,
    reads: Vec<char>,
    nested: Option<Box<File>>,
}
impl File {
    fn unit(&mut self) -> &mut Unit {
        self.unit.get_or_insert_with(|| Box::new(Unit::new(true)))
    }
}
impl SaveIo for File {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        let value = match field {
            Primitive::ReadI32(v) => {
                self.reads.push('i');
                self.data.pop_front().map(|x| *v = x as i32)
            }
            Primitive::ReadU32(v) => {
                self.reads.push('u');
                if let Some(inner) = self.nested.as_deref_mut() {
                    assert_eq!(build_queue(inner, 0xf8), 0);
                }
                self.data.pop_front().map(|x| *v = x as u32)
            }
            Primitive::ReadF32(v) => self.floats.pop_front().map(|x| *v = x),
            _ => panic!("unexpected field {field:?}"),
        };
        i32::from(value.is_none())
    }
}
impl Restore for File {
    fn edit(&mut self, edit: UnitEdit) {
        edit.apply(self.unit());
    }
    fn turrets(&self) -> Vec<f32> {
        self.turrets.clone()
    }
    fn defer(&mut self, state: EeUnitsLiveState) {
        self.registered.push(state)
    }
}

#[test]
fn build_flags_are_local_to_each_load_and_absent_before_0xf8() {
    let mut f = File {
        data: [1, 44, -1].into(),
        nested: Some(Box::new(File { data: [1, 33, 7].into(), ..Default::default() })),
        ..Default::default()
    };
    assert_eq!(build_queue(&mut f, 0xf8), 0);
    let entry = |tech, flag| EeUnitsProductionEntry { mTechnology: tech, mFlag: flag };
    assert_eq!(f.unit().complex.mBuildQueue, [entry(44, -1)]);
    assert_eq!(f.nested.as_mut().unwrap().unit().complex.mBuildQueue, [entry(33, 7)]);
    assert_eq!(f.reads, ['i', 'i', 'u']);
    f.data = [2, 10, 11].into();
    assert_eq!(build_queue(&mut f, 0xf7), 0);
    assert_eq!(f.unit().complex.mBuildQueue, [entry(10, 0), entry(11, 0)]);
    f.nested = None;
    f.data = [3, 10].into();
    assert_eq!(build_queue(&mut f, 0xf8), 1);
    assert!(f.unit().complex.mBuildQueue.is_empty());
}

#[test]
fn the_id_lists_carry_the_value_through() {
    let mut f = File { data: [2, 7, 8].into(), ..Default::default() };
    let mut value = 99;
    assert_eq!(ids(&mut f, UnitEdit::ClearCargo, UnitEdit::PushCargo, &mut value), 0);
    assert_eq!(value, 8);
    assert_eq!(f.unit().pending_load_refs().unwrap().cargo, [7, 8]);
    f.data = [2].into();
    assert_eq!(ids(&mut f, UnitEdit::ClearCargo, UnitEdit::PushCargo, &mut value), 1);
    assert_eq!(value, 8);
    assert!(f.unit().pending_load_refs().unwrap().cargo.is_empty());
}

#[test]
fn the_held_units_set_even_a_failed_read_and_leave_on_the_next() {
    let mut f = File { data: [3, 7].into(), ..Default::default() };
    let mut value = 4;
    assert_eq!(held_units(&mut f, &mut value), (1, true));
    let ids = &f.unit().pending_load_refs().unwrap().held_units;
    assert_eq!(ids.len(), 3);
    assert_eq!(&ids[..2], &[7, 7]);
    f.data = [1].into();
    assert_eq!(held_units(&mut f, &mut value), (1, false));
    assert_eq!(f.unit().pending_load_refs().unwrap().held_units, [7]);
}

#[test]
fn the_unit_variables_go_to_their_slots() {
    let mut f = File { data: [2, 30, 31].into(), ..Default::default() };
    f.unit().complex.mUnitVariables = vec![0, 0, 9];
    let mut state = 0;
    assert_eq!(unit_variables(&mut f, &mut state), 0);
    assert_eq!(state, 31);
    assert_eq!(f.unit().complex.mUnitVariables, [30, 31, 9]);
}

#[test]
fn the_live_state_registers_its_contacts_and_itself() {
    // next frame, AI state, trigger time, 1 attacker (6), 1 tile (2), then the running state's 7, 2 contacts
    let longs = [5, 6, 7, 1, 1, 2, 3, 4, 50, 60, 1, 8, 9, 100, 0, 3, 100000, 20, 0, 40, 2, 71, 72];
    let mut f = File {
        data: longs.into(),
        floats: [0.5, 1.0, 0.25, 0.75, 2.0].into(),
        turrets: vec![0.5],

        ..Default::default()
    };
    assert_eq!(live_state(&mut f, true), 0);
    assert_eq!(f.registered.len(), 1);
    let state = &f.registered[0];
    assert!(state.running);
    assert_eq!(state.frame, 100);
    assert_eq!(state.bounded_path_tiles, [(8, 9)]);
    assert!(f.data.is_empty() && f.floats.is_empty());
    assert_eq!(state.turret_angles, [0.5]);
    assert_eq!(state.contacts.as_deref(), Some(&[71u32, 72][..]));
    // a later unit does not register the restore again; no running state, no contacts
    let mut f = File { data: [5, 6, 7, 0, 0].into(), floats: [0.0; 5].into(), ..Default::default() };
    assert_eq!(live_state(&mut f, false), 0);
    assert_eq!(f.registered.len(), 1);
    assert_eq!(f.registered[0].contacts, None);
    // a failed read registers nothing
    let mut f = File { data: [5].into(), floats: [0.0; 5].into(), ..Default::default() };
    assert_eq!(live_state(&mut f, true), 1);
    assert!(f.registered.is_empty());
}

#[test]
fn the_live_state_is_put_back_on_the_world_unit_only() {
    use crate::units::rec::with_unit;
    use crate::world::{game_hooks::with_world_mut, Unit};
    let (unit, queue) = with_world_mut(|w| {
        let mut u = Box::new(Unit::new(true));
        u.complex.mTurretAngles = vec![3., 4.];
        (w.units_mut().insert(u, false).1, w.shared.fixups.clone())
    });
    let mut s = EeUnitsLiveState {
        contacts: None,
        animation_fraction: 0.75,
        next_frame: -1,
        collision_radius: 2.5,
        push_velocity_x: -1.,
        push_velocity_y: 0.5,
        f24c: 7.,
        ai_state: 7,
        next_trigger_time: 981,
        ignored_targets: vec![[1, 2, 3, 4, -1, 6]],
        bounded_path_tiles: vec![(5, -9)],
        running: true,
        frame: 33,
        flight_time: -5,
        rotting_away_time: 6,
        current_research: -2,
        last_hit_points: 321,
        garrison_count: 4,
        power: 11,
        turret_angles: vec![0.25, 0.75],
    };
    let restore = |current, state, parts: Box<dyn FnOnce() -> usize + Send>| {
        let step = crate::world::game_hooks::WorldFixup::Then(Box::new(move |world| {
            live_apply(world, unit, current, state, parts)
        }));
        queue.queue(step);
        queue.run(|step| {
            let post = with_world_mut(|w| step.apply(w));
            if let Some(commit) = post.and_then(|run| run()) {
                with_world_mut(commit);
            }
        });
    };
    restore(0, s.clone(), Box::new(|| panic!("stale unit")));
    assert!(with_unit(unit, |u| u.complex.mIgnoredTargets.is_empty()).unwrap());
    restore(
        unit,
        s.clone(),
        Box::new(move || {
            // Model lookup can re-enter after the scalar and list edits.
            with_unit(unit, |u| assert_eq!(u.physical_model.frame, 33)).unwrap();
            1
        }),
    );
    with_unit(unit, |u| {
        let x = &u.complex;
        assert_eq!((x.mAnimationFraction, x.mNextFrame, x.mCollisionRadius), (0.75, -1, 2.5));
        assert_eq!(
            (x.mPushVelocityX, x.mPushVelocityY, x.mF24C, x.mAIState, x.mNextTriggerTime),
            (-1., 0.5, 7., 7, 981)
        );
        assert_eq!(
            (x.mFlightTime, x.mRottingAwayTime, x.mCurrentResearch, x.mLastHitPoints, x.mGarrisonCount, x.mPower),
            (-5, 6, -2, 321, 4, 11)
        );
        let target = &x.mIgnoredTargets[0];
        assert_eq!(
            (target.mTileX, target.mTileY, target.mFromX, target.mFromY, target.mUnitID, target.mTime),
            (1, 2, 3, 4, u32::MAX, 6)
        );
        assert_eq!(x.mBoundedPathTiles, [EeUnitsTilePoint { mX: 5, mY: -9 }]);
        assert_eq!(x.mTurretAngles, [0.25, 4.]);
    })
    .unwrap();
    s.running = false;
    s.frame = 0;
    s.power = 0;
    s.ignored_targets.clear();
    s.bounded_path_tiles.clear();
    s.turret_angles.push(1.25);
    restore(unit, s, Box::new(|| 3));
    with_unit(unit, |u| {
        assert_eq!((u.physical_model.frame, u.complex.mPower), (33, 11));
        assert!(u.complex.mIgnoredTargets.is_empty() && u.complex.mBoundedPathTiles.is_empty());
        assert_eq!(u.complex.mTurretAngles, [0.25, 0.75]);
    })
    .unwrap();
}

#[test]
fn model_lookup_can_replace_the_unit_before_angle_restoration() {
    use crate::world::Unit;
    let mut world = crate::World::new();
    let (old, unit) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let state = EeUnitsLiveState { turret_angles: vec![4.], ..Default::default() };
    let post = live_apply(&mut world, unit, unit, state, || 1).unwrap();
    let mut old_record = world.units_mut().remove(old).unwrap();
    old_record.unit.complex.mTurretAngles = vec![8.];
    let (new, handle) = world.units_mut().insert(old_record.unit, false);
    assert_eq!(handle, unit);
    assert_ne!(new, old);
    post().unwrap()(&mut world);
    assert_eq!(world.units().get(new).unwrap().complex.mTurretAngles, [8.]);
}
