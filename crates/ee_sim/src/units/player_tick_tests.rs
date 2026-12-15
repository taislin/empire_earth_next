use super::*;
use crate::units::player::EeUnitsQueued;

/// A player: herds (next update, active, state), units (hit points, max, healed), the records' fields and queue
/// (`fields`), and the calls made.
#[derive(Default)]
struct Mock {
    herds: Vec<(u32, bool, u32)>,
    state_after_update: Option<u32>,
    units: Vec<(i32, i32, bool)>,
    tick_ms: i64,
    tick_time: f32,
    game_time: u32,
    epoch: i64,
    advance_empty: bool,
    add_on_apply: Option<u32>,
    queue: Box<EeUnitsQueued>,
    instant: bool,
    heals: bool,
    heal_timer: f32,
    log: Vec<String>,
    viewed: [bool; 2],
}

impl Mock {
    fn with_queue(entries: &[(u32, f32, Vec<u32>)]) -> Self {
        let mut m = Mock::default();
        for (k, f, v) in entries {
            m.queue.map.insert(*k, (*f, v.clone()));
        }
        m
    }
    fn queued(&self) -> Vec<(u32, f32, Vec<u32>)> {
        self.queue.map.iter().map(|(k, e)| (*k, e.0, e.1.clone())).collect()
    }
}

impl PlayerTickHost for Mock {
    type Herd = usize;
    fn healing(&self, ticks: i32) -> Option<(f32, i32)> {
        self.heals.then_some((self.heal_timer - ticks as f32, self.epoch as i32))
    }
    fn set_heal_timer(&mut self, value: f32) {
        self.heal_timer = value;
    }
    fn queued_due(&mut self, after: Option<u32>) -> Option<(u32, QueuedStep)> {
        next_due(&mut self.queue, after, self.tick_time, self.instant)
    }
    fn queued_finish(&mut self, key: u32, pop: bool) {
        if let Some(e) = self.queue.map.get_mut(&key) {
            if pop && !e.1.is_empty() {
                e.1.remove(0);
            }
            e.0 = 0.0;
        }
    }
    fn queued_remove(&mut self, key: u32) {
        self.queue.map.remove(&key);
    }
    fn selected_view_alone(&self) -> bool {
        self.viewed[1]
    }
    fn begin_tick(&self) -> (bool, bool) {
        self.viewed.into()
    }
    fn unview(&mut self) {
        self.log.push("unview".into());
        self.viewed[1] = true;
    }
    fn unselect_viewed(&mut self) {
        self.log.push("unselect".into());
    }
    fn validate_groups(&mut self) {
        self.log.push("validate".into());
    }
    fn herd_count(&self) -> i32 {
        self.herds.len() as i32
    }
    fn game_time(&self) -> u32 {
        self.game_time
    }
    fn herd(&self, index: usize, time: Option<u32>) -> Option<HerdTick<Self::Herd>> {
        let &(next, active, state) = self.herds.get(index)?;
        Some(HerdTick {
            due: time.is_some_and(|t| next <= t && active).then_some(index),
            ended_members: (state == 0xb).then(|| vec![index as u64]),
        })
    }
    fn update_herd(&mut self, index: usize, time: u32) {
        self.log.push(format!("herd {index} update {time}"));
        if let Some(state) = self.state_after_update {
            self.herds[index].2 = state;
        }
    }
    fn kill_herd(&mut self, members: &[u64]) {
        let index = members[0];
        self.log.push(format!("herd {index} kill"));
    }
    fn update_air_traffic(&mut self) {
        self.log.push("air".into());
    }
    fn tick_events(&mut self) {
        assert_eq!(self.log.pop().as_deref(), Some("air"));
        self.log.push("air events".into());
    }
    fn apply_improvement(&mut self, key: u32, improvement: u32) {
        self.log.push(format!("apply {key} {improvement}"));
        if let Some(next) = self.add_on_apply.take() {
            self.queue.map.insert(next, (1.0, vec![5]));
            self.instant = true;
        }
    }
    fn advance_improvement(&mut self, key: u32) -> bool {
        let e = self.queue.map.get_mut(&key).expect("the walk's entry");
        if e.1.is_empty() || self.advance_empty {
            self.log.push(format!("erase {key}"));
            return true;
        }
        e.0 = 30.0;
        false
    }
    fn tick_ms(&self) -> i32 {
        self.tick_ms as i32
    }
    fn heal_amount(&self, epoch: i32) -> i32 {
        heal_amount(10, epoch, 3, 0.5)
    }
    fn next_healed(&self, previous: u64) -> Option<(u64, i32, i32)> {
        self.units.iter().enumerate().skip(previous as usize).find(|(_, u)| u.2).map(|(i, u)| (i as u64 + 1, u.0, u.1))
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.units[unit as usize - 1].0 = value;
        self.log.push(format!("unit {unit} hp {value}"));
    }
}

#[test]
fn selected_view_is_checked_after_reentrant_unview() {
    let mut m = Mock { viewed: [true, false], ..Default::default() };
    update_player(&mut m);
    assert_eq!(m.log, ["unview", "unselect", "validate", "air events"]);
    m.log.clear();
    m.viewed = [false, true];
    update_player(&mut m);
    assert_eq!(m.log, ["unselect", "validate", "air events"]);
}

fn run(m: &mut Mock, rec: &mut EeUnitsPlayerSaved) {
    m.heal_timer = rec.mHealTimer;
    update_player(m);
    rec.mHealTimer = m.heal_timer;
}

#[test]
fn herd_end_is_checked_after_the_update() {
    for (before, after, killed) in [(0, 0xb, true), (0xb, 0, false)] {
        let mut m = Mock { herds: vec![(0, true, before)], state_after_update: Some(after), ..Default::default() };
        update_player(&mut m);
        assert_eq!(m.log.iter().any(|s| s == "herd 0 kill"), killed);
    }
}

#[test]
fn herds_update_when_due_and_end_in_state_0xb() {
    let mut m =
        Mock { herds: vec![(100, true, 0), (200, true, 0xb), (50, false, 0)], game_time: 150, ..Default::default() };
    run(&mut m, &mut EeUnitsPlayerSaved::default());
    assert_eq!(m.log, vec!["validate", "herd 1 kill", "herd 0 update 150", "air events"]);
}

#[test]
fn queued_timers_count_down_apply_and_erase() {
    let mut m = Mock::with_queue(&[(3, 2.0, vec![7, 8]), (5, 0.5, vec![9]), (6, 0.0, vec![]), (9, 0.0, vec![4])]);
    m.tick_time = 1.0;
    run(&mut m, &mut EeUnitsPlayerSaved::default());
    // 3 still runs (1.0 left); 5 runs out: 9 applied, its list empty, erased; 6 empty: erased; 9 idle: started
    assert_eq!(m.log, vec!["validate", "air events", "apply 5 9", "erase 5", "erase 6"]);
    assert_eq!(m.queued(), vec![(3, 1.0, vec![7, 8]), (9, 30.0, vec![4])]);
}

#[test]
fn queued_timers_resume_after_the_callback_with_current_keys_and_build_mode() {
    let mut m = Mock::with_queue(&[(1, 10.0, vec![1]), (2, 1.0, vec![2]), (4, 10.0, vec![4])]);
    m.tick_time = 1.0;
    m.add_on_apply = Some(3);
    tick_queued(&mut m);
    assert_eq!(m.log, vec!["apply 2 2", "erase 2", "apply 3 5", "erase 3"]);
    assert_eq!(m.queued(), vec![(1, 9.0, vec![1]), (4, 1.0, vec![4])]);
}

#[test]
fn instant_build_caps_a_timer_at_one() {
    let mut m = Mock::with_queue(&[(3, 20.0, vec![7])]);
    m.tick_time = 1.0;
    m.instant = true;
    run(&mut m, &mut EeUnitsPlayerSaved::default());
    assert_eq!(m.queued()[0].1, 1.0);
    // and one more tick applies it
    run(&mut m, &mut EeUnitsPlayerSaved::default());
    assert!(m.log.contains(&"apply 3 7".to_string()));
}

#[test]
fn the_heal_waits_for_its_timer() {
    let mut rec = EeUnitsPlayerSaved { mHealTimer: 500.0, ..Default::default() };
    let mut m = Mock { heals: true, tick_ms: 100, units: vec![(5, 50, true)], ..Default::default() };
    run(&mut m, &mut rec);
    assert_eq!(rec.mHealTimer, 400.0);
    assert_eq!(m.units[0].0, 5);
    // without healing the timer is left alone
    let mut m = Mock { heals: false, tick_ms: 100, ..Default::default() };
    run(&mut m, &mut rec);
    assert_eq!(rec.mHealTimer, 400.0);
}

#[test]
fn the_heal_raises_living_healed_units_to_their_maximum() {
    // epoch 7: 10 + (long)((7 / 3) * 0.5 * 10) = 20
    let mut rec = EeUnitsPlayerSaved { mHealTimer: 50.0, ..Default::default() };
    let mut m = Mock {
        heals: true,
        tick_ms: 100,
        epoch: 7,
        units: vec![(5, 50, true), (45, 50, true), (0, 50, true), (5, 50, false)],
        ..Default::default()
    };
    run(&mut m, &mut rec);
    assert_eq!(rec.mHealTimer, EE_UNITS_PLAYER_HEAL_INTERVAL);
    let hp: Vec<i32> = m.units.iter().map(|u| u.0).collect();
    assert_eq!(hp, vec![25, 50, 0, 5]);
}

#[test]
fn a_negative_tick_counts_as_zero() {
    let mut rec = EeUnitsPlayerSaved { mHealTimer: 50.0, ..Default::default() };
    let mut m = Mock { heals: true, tick_ms: -100, ..Default::default() };
    run(&mut m, &mut rec);
    assert_eq!(rec.mHealTimer, 50.0);
}

#[test]
fn the_heal_amount_truncates_its_float_product() {
    assert_eq!(heal_amount(10, 7, 3, 0.5), 20);
    assert_eq!(heal_amount(10, 2, 3, 0.5), 10);
    assert_eq!(heal_amount(7, 5, 1, 0.33), 7 + 11);
    assert_eq!(truncate(f32::NAN), i32::MIN);
    assert_eq!(truncate(3e9), i32::MIN);
    assert_eq!(truncate(-2.9), -2);
}

#[test]
fn reset_sets_the_records_fields_in_two_parts() {
    let mut r = EeUnitsPlayerSaved {
        mResourceCaps: [9; 7],
        mTributes: [3; 10],
        mResourceTrade: [4; 5],
        mInsuranceRefunds: [5; 5],
        mNumVitalBuildings: 2,
        mChatType: 3,
        mFreeUnitInterval: 6,
        mHealTimer: 9.0,
        ..Default::default()
    };
    reset(&mut r, 2);
    assert_eq!(r.mResourceCaps, [0; 7], "all seven (0 and 1 too: the checksum sums them)");
    let mut enemies = [1; 17];
    enemies[2] = 0;
    assert_eq!(r.mEnemies, enemies);
    assert_eq!((r.mChatType, r.mFreeUnitInterval, r.mHealTimer), (1, 1, 0.0));
    assert!(r.mSharedLOS && r.mSendChatMessage.iter().all(|&s| s));
    assert_eq!(r.mTributes, [0; 10]);
    assert_eq!((r.mResourceTrade, r.mNumVitalBuildings), ([4; 5], 2));
    reset_trade_and_buildings(&mut r);
    assert_eq!((r.mResourceTrade, r.mInsuranceRefunds, r.mNumVitalBuildings), ([0; 5], [0; 5], 0));
}

#[test]
fn healing_starts_only_after_installing_the_player() {
    use super::super::player::PlayerQuery;
    let mut world = crate::World::new();
    let mut p = Box::new(crate::world::Player::new());
    p.fields.mHealsUnits = true;
    p.saved.mHealTimer = 50.0;
    let handle = world.register_unplaced_player(p);
    assert_eq!(HealClock(50).read(&world, handle), None);
    world.install_player_from_handle(crate::ids::PlayerId::new(2).unwrap(), handle);
    assert_eq!(HealClock(30).read(&world, handle), Some((20.0, 0)));
    assert_eq!(HealClock(50).read(&world, handle), Some((0.0, 0)));
    assert_eq!(NextHealed(0).read(&world, handle), None);
}

#[test]
fn scheduling_begins_even_without_a_player_and_samples_the_first_view_before_callbacks() {
    use super::super::player::PlayerQuery;
    use super::super::player_objects::RtsUnitHandle;
    let mut w = crate::World::new();
    w.update_order.reset(&[1, 2, 3]);
    let empty = BeginTick { detection_unit: 2, game_time: 0, first: None };
    assert_eq!(empty.prepare(&mut w), None);
    assert_eq!(w.collision_period, 2);
    let (id, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let mut pl = Box::new(crate::world::Player::new());
    pl.objects.mViewedUnit = RtsUnitHandle::from_raw(handle as usize);
    let player = w.register_unplaced_player(pl);
    let first = BeginTick { detection_unit: 1, game_time: 55, first: Some(player) }.prepare(&mut w);
    assert_eq!(w.collision_period, 3);
    assert_eq!(first, Some((player, (true, false))));
    w.units_mut().add_holder(id);
    assert_eq!(ViewedUnits::Begin(55).read(&w, player), (false, false));
}
