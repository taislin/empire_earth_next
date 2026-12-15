//! The scenario capture records over a table world: each record's bytes as the C++ wrote them.

use std::collections::HashMap;

use super::*;
use crate::app::capture_record::Record;

/// Saves write their element ID into the file.
#[derive(Default)]
struct Table {
    committed: Vec<Record>,
    session: CaptureSession,

    manager: u64,
    seed: u32,
    players: usize,
    lists: HashMap<(u64, ScenarioElementKind), Vec<u64>>,
    units: HashMap<u64, Vec<u32>>,
    links: HashMap<u64, (u32, u64)>,
    first: u64,
    clock: CaptureClock,
    last: u32,
    checksums: Vec<u32>,
    texts: HashMap<CaptureText, Vec<u8>>,
    reads: Vec<CaptureText>,
    made: usize,
    freed: usize,
}

impl CaptureWorld for Table {
    fn owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
        crate::scenario::world_views::fixture_scene(None).owner()
    }
    fn commit(&mut self, record: Record) {
        self.committed.push(record);
    }

    fn session<R>(&mut self, f: impl FnOnce(&mut CaptureSession) -> R) -> R {
        f(&mut self.session)
    }

    fn new_file(&mut self) -> EeFsMemFileObj {
        self.made += 1;
        EeFsMemFileObj::new(EeFsMemFile::new(1000, true, 1))
    }

    fn finish_file(&mut self, file: EeFsMemFileObj) {
        drop(file);
        self.freed += 1;
    }

    fn save_file(
        &mut self,
        _kind: CaptureSave,
        object: u64,
        file: &mut EeFsMemFileObj,
        _: EeScenarioCapVersion,
    ) -> i64 {
        file.state_mut().write(&object.to_le_bytes());
        0
    }

    fn seed(&mut self) -> u32 {
        self.seed
    }
    fn scene(&mut self) -> CaptureScene {
        CaptureScene { manager: self.manager, cinematic: self.clock.cinematic, players: self.players }
    }
    fn player(&mut self, _: usize) -> u64 {
        0
    }
    fn group_counts(&mut self, _: u64) -> [u32; 2] {
        [0; 2]
    }
    fn list_len(&mut self, m: u64, list: ScenarioElementKind) -> usize {
        self.lists.get(&(m, list)).map_or(0, Vec::len)
    }
    fn element(&mut self, m: u64, list: ScenarioElementKind, index: usize) -> u64 {
        self.lists.get(&(m, list)).and_then(|list| list.get(index)).copied().unwrap_or_default()
    }
    fn object_units(&mut self, object: u64) -> Vec<u32> {
        self.units.get(&object).cloned().unwrap_or_default()
    }
    fn last_checksum(&mut self) -> u32 {
        self.last
    }
    fn checksum(&mut self, flags: u32) -> u32 {
        self.checksums.push(flags);
        self.last = 0;
        0
    }
    fn restore_checksum(&mut self, sum: u32) {
        self.checksums.push(sum);
        self.last = sum;
    }
    fn placed_after(&mut self, previous: Option<u64>) -> std::ops::ControlFlow<u32, u64> {
        match previous.map_or(self.first, |unit| self.links[&unit].1) {
            0 => std::ops::ControlFlow::Break(0),
            next => std::ops::ControlFlow::Continue(next),
        }
    }
    fn unit_checksum(&mut self, unit: u64) -> u32 {
        self.links[&unit].0
    }
    fn find_unit(&mut self, _: u32) -> u64 {
        0
    }
    fn behavior_index(&mut self, _: u64) -> i32 {
        -1
    }
    fn clock(&mut self) -> CaptureClock {
        self.clock
    }
    fn text_bytes(&mut self, query: CaptureText) -> Option<Vec<u8>> {
        self.reads.push(query);
        self.texts.get(&query).cloned()
    }
    fn upgrade_fields(&mut self, upgrade: crate::ids::StatsHandle) -> EeUnitsUnitClassUpgradeFields {
        assert_eq!(upgrade.raw_u64(), 88);
        EeUnitsUnitClassUpgradeFields { mAttack: -0.5, mMaxHitPoints: 42, mCameraFocus: 1.25, ..Default::default() }
    }
}

fn words(r: &Record) -> Vec<u32> {
    r.data.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

fn fnv_text(t: &str) -> u64 {
    fnv(FNV_BASIS, t.as_bytes())
}

#[test]
fn a_condition_record_holds_its_numbers_texts_clock_and_seeds() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Conditions);
    crate::scenario::store::with_condition_mut(cid, |c| {
        c.mFields = EeScenarioConditionFields {
            mType: 3,
            mTechnology: -2,
            mID: 9,
            mUsesHour: true,
            mIsTriggerOn: true,
            ..Default::default()
        };
    });
    let c = cid.to_raw();
    w.texts.insert(CaptureText::ConditionChat(c), b"hello".to_vec());
    let mid = crate::scenario::store::new_manager();
    crate::scenario::store::with_manager_mut(mid, |m| m.fields.mTime = 1.5);
    w.manager = mid.to_raw();
    w.texts.insert(CaptureText::LastChat(mid.to_raw()), b"Hello there".to_vec());
    w.seed = 77;
    condition(&mut w, c, true, 5);
    let r = &w.committed;
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].tag, u32::from_le_bytes(*b"SMCE"));
    let v = words(&r[0]);
    assert_eq!(&v[..8], &[9, 3, 0, 0, 0, 0, 0, (-2i32) as u32]);
    // the id and 15 numbers, then the flags word, the texts' hashes, the clock, the seeds and the result
    assert_eq!(v[16], 1 | 16);
    let d = &r[0].data;
    assert_eq!(u64::from_le_bytes(d[68..76].try_into().unwrap()), fnv_text("hello"));
    assert_eq!(u64::from_le_bytes(d[76..84].try_into().unwrap()), fnv_text("Hello there"));
    assert_eq!(f32::from_le_bytes(d[84..88].try_into().unwrap()), 1.5);
    assert_eq!(&v[22..], &[5, 77, 1]);
    crate::scenario::store::remove_manager(mid);
    crate::scenario::store::remove_element(cid);
}

#[test]
fn a_condition_without_a_manager_has_empty_texts_and_clock() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Conditions);
    crate::scenario::store::with_condition_mut(cid, |c| c.mFields = EeScenarioConditionFields::default());
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_element(cid);
    let r = &w.committed;
    let d = &r[0].data;
    assert_eq!(u64::from_le_bytes(d[68..76].try_into().unwrap()), FNV_BASIS); // a null chat text
    assert_eq!(u64::from_le_bytes(d[76..84].try_into().unwrap()), 0);
    assert!(!w.reads.iter().any(|q| matches!(q, CaptureText::LastChat(_))));
}

#[test]
fn interleaved_worlds_keep_separate_record_streams() {
    let mut first = Table::default();
    let mut second = Table::default();
    players(&mut first, 1, false, 2, None, 11);
    players(&mut second, 1, false, 2, None, 22);
    players(&mut first, 1, false, 2, None, 33);
    assert_eq!(first.committed.len(), 2);
    assert_eq!(second.committed.len(), 1);
    assert_eq!(words(&first.committed[0]), [1, 0, 2, u32::MAX, 0, 11, 0]);
    assert_eq!(words(&first.committed[1]), [1, 0, 2, u32::MAX, 0, 33, 0]);
    assert_eq!(words(&second.committed[0]), [1, 0, 2, u32::MAX, 0, 22, 0]);
}

#[test]
fn player_capture_preserves_missing_empty_and_ordered_lists() {
    let mut w = Table { players: 8, seed: 23, ..Default::default() };
    players(&mut w, 1, false, 2, None, 17);
    players(&mut w, 1, false, 2, Some(&[]), 17);
    players(&mut w, 1, false, 2, Some(&[3, -1, 2]), 17);
    let records = &w.committed;
    assert_eq!(records.len(), 3);
    assert_eq!(words(&records[0]), [1, 0, 2, u32::MAX, 8, 17, 23]);
    assert_eq!(words(&records[1]), [1, 0, 2, 0, 8, 17, 23]);
    assert_eq!(words(&records[2]), [1, 0, 2, 3, 3, u32::MAX, 2, 8, 17, 23]);
}

#[test]
fn an_object_evaluate_keeps_the_choices_and_areas_inside_it_out() {
    let mut w = Table::default();
    let oid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Objects);
    crate::scenario::store::with_object_mut(oid, |o| {
        o.mFields = EeScenarioObjectFields { mOwner: 4, mIsDynamic: true, ..Default::default() };
    });
    let o = oid.to_raw();

    w.units.insert(o, vec![7, 8]);
    w.manager = 0x200;
    w.lists.insert((w.manager, ScenarioElementKind::Objects), vec![0, 0, o]);
    let before = object_begin(&mut w, o);
    let mut hash = FNV_BASIS;
    for id in [7u32, 8] {
        hash = fnv(hash, &id.to_le_bytes());
    }
    assert_eq!(before, EeScenarioCapObjectBefore { mCount: 2, mHash: hash, mSeed: 0 });
    players(&mut w, 1, true, 2, None, 0);
    area(&mut w, 0x30, 0, 0, 0, 0, 0, 0);
    object_end(&mut w, o, true, true, &before);
    players(&mut w, 1, true, 2, None, 0);
    let r = &w.committed;
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].tag, u32::from_le_bytes(*b"SMOB"));
    let v = words(&r[0]);
    assert_eq!(v[0], 2); // the object's index
    assert_eq!(v[1..3], [0, 4]); // mL64, mOwner
    assert_eq!(v[23], 2); // mIsAttributePercent clear, the dead flag
    assert_eq!(r[1].tag, u32::from_le_bytes(*b"SMCP"));
    assert_eq!(words(&r[1])[3], 0xffff_ffff); // no list
}

#[test]
fn a_saved_list_hashes_its_elements_saves_and_stops_at_the_first_error() {
    let mut w = Table::default();

    w.lists.insert((0x200, ScenarioElementKind::Triggers), vec![0x41, 0x42]);
    saved(&mut w, 0x200, 1, 0, 0);
    let r = &w.committed;
    assert_eq!(r[0].tag, u32::from_le_bytes(*b"SMSV"));
    let d = &r[0].data;
    assert_eq!(u32::from_le_bytes(d[8..12].try_into().unwrap()), 2);
    let mut bytes = 0x41u64.to_le_bytes().to_vec();
    bytes.extend_from_slice(&0x42u64.to_le_bytes());
    assert_eq!(u64::from_le_bytes(d[16..24].try_into().unwrap()), fnv(FNV_BASIS, &bytes));
    // an empty list: no saves, the empty hash
    assert_eq!(u64::from_le_bytes(d[32..40].try_into().unwrap()), FNV_BASIS);
    // every file made was freed
    assert_eq!((w.made, w.freed), (7, 7));
}

#[test]
fn an_effect_world_restores_the_last_sum_and_walks_the_units() {
    let mut w = Table::default();
    let eid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Effects);
    crate::scenario::store::with_effect_mut(eid, |e| {
        e.mFields = EeScenarioEffectFields { mID: 6, ..Default::default() };
    });
    w.manager = 0x200;

    w.last = 1234;
    w.first = 0x60;
    w.links.insert(0x60, (10, 0x61));
    w.links.insert(0x61, (20, 0));
    w.clock.speed = 2.0;
    effect_world(&mut w, eid.to_raw(), 0);
    let r = &w.committed;
    assert_eq!(r[0].tag, u32::from_le_bytes(*b"SMEW"));

    assert_eq!(w.checksums, [0x153, 1234]);
    assert_eq!(w.last, 1234);
    let v = words(&r[0]);
    // id, save result, hash (2 words), the sum, the count and the units' sum
    assert_eq!((v[0], v[5], v[6]), (6, 2, 30));
    // five objects missing, no players, then three media hashes, the counts, the triggers, the time of day
    assert_eq!(&v[8..13], &[0xffff_ffff; 5]);
    let speed_at = 13 + 1 + 6 + 2 + 1 + 1;
    assert_eq!(f32::from_bits(v[speed_at]), 2.0);
}

#[test]
fn every_120th_round_records_the_saves_too() {
    let mut w = Table::default();
    let mid = crate::scenario::store::new_manager();
    w.session.rounds = 118;
    update(&mut w, mid.to_raw(), true, 0);
    update(&mut w, mid.to_raw(), true, 0);
    crate::scenario::store::remove_manager(mid);
    let tags: Vec<u32> = w.committed.iter().map(|r| r.tag).collect();
    let (up, sv) = (u32::from_le_bytes(*b"SMUP"), u32::from_le_bytes(*b"SMSV"));
    assert_eq!(tags, vec![up, sv, up]);
}

// Scenario records are loaded by element ID from the store.
#[test]
fn the_manager_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Conditions);
    let mid = crate::scenario::store::new_manager();
    crate::scenario::store::with_manager_mut(mid, |m| m.fields.mTime = 2.5);
    w.manager = mid.to_raw();
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_manager(mid);
    crate::scenario::store::remove_element(cid);
    let d = &w.committed[0].data;
    assert_eq!(f32::from_le_bytes(d[84..88].try_into().unwrap()), 2.5);
}

#[test]
fn the_condition_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Conditions);
    crate::scenario::store::with_condition_mut(cid, |c| {
        c.mFields = EeScenarioConditionFields { mID: 41, mType: 2, ..Default::default() };
    });
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_element(cid);
    assert_eq!(&words(&w.committed[0])[..2], &[41, 2]);
}

#[test]
fn the_trigger_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let tid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Triggers);
    crate::scenario::store::with_trigger_mut(tid, |t| {
        t.mFields = EeScenarioTriggerFields { mID: 23, mIsOn: true, mConditionStartTime: 900, ..Default::default() };
    });
    let before = trigger_before(tid.to_raw());
    assert_eq!(before, EeScenarioCapTriggerBefore { mIsOn: true, mHasFired: false, mStart: 900 });
    trigger(&mut w, tid.to_raw(), &before, 0.0, 0);
    crate::scenario::store::remove_element(tid);
    assert_eq!(words(&w.committed[0])[0], 23);
    // a trigger gone from the store reads as the empty record
    assert_eq!(trigger_before(tid.to_raw()), EeScenarioCapTriggerBefore::default());
}

#[test]
fn the_object_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let oid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Objects);
    crate::scenario::store::with_object_mut(oid, |o| {
        o.mFields = EeScenarioObjectFields { mL64: 12, mOwner: 3, ..Default::default() };
    });
    let before = object_begin(&mut w, oid.to_raw());
    object_end(&mut w, oid.to_raw(), false, false, &before);
    crate::scenario::store::remove_element(oid);
    assert_eq!(words(&w.committed[0])[1..3], [12, 3]);
}

#[test]
fn the_effect_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let eid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Effects);
    crate::scenario::store::with_effect_mut(eid, |e| {
        e.mFields = EeScenarioEffectFields { mID: 17, ..Default::default() };
    });
    w.manager = 0x200;
    effect_world(&mut w, eid.to_raw(), 0);
    crate::scenario::store::remove_element(eid);
    assert_eq!(words(&w.committed[0])[0], 17);
}

#[test]
fn nested_evaluations_and_rounds_are_local_to_the_world() {
    let mut first = crate::World::new();
    let mut second = crate::World::new();
    let a = first.scenario_mut().capture_mut();
    let b = second.scenario_mut().capture_mut();
    a.begin_object();
    a.begin_object();
    a.end_object();
    assert!(a.in_object());
    assert!(!b.in_object());
    std::thread::scope(|scope| {
        scope.spawn(|| assert!(!a.in_object())).join().unwrap();
    });
    a.end_object();
    assert!(!a.in_object());
    assert_eq!(a.next_round(), 1);
    assert_eq!(a.next_round(), 2);
    assert_eq!(b.next_round(), 1);
}

#[test]
fn class_change_preserves_signed_player_and_optional_upgrade_words() {
    let mut w = Table { seed: 13, ..Default::default() };
    let args = [1, 2, 3, 4, 5, 6, 7];
    unit_change(&mut w, ChangeTarget::Class { player_id: -1, upgrade: None }, &args, 11, 0);
    unit_change(
        &mut w,
        ChangeTarget::Class { player_id: 4, upgrade: crate::ids::StatsHandle::from_u64(88) },
        &args,
        11,
        0,
    );
    assert_eq!(words(&w.committed[0]), [1, 1, 2, 3, 4, 5, 6, 7, 11, 13, u32::MAX, 0]);
    let data = words(&w.committed[1]);
    assert_eq!(&data[..12], &[1, 1, 2, 3, 4, 5, 6, 7, 11, 13, 4, 1]);
    assert_eq!(data[19], (-0.5f32).to_bits());
    assert_eq!(data[25], 42);
    assert_eq!(data.last(), Some(&1.25f32.to_bits()));
}

#[test]
fn unit_change_keeps_signed_fields_and_writes_variables_without_a_length() {
    let f = crate::world::view_tests::fixture();
    let unit = f.soldier_addr as u64;
    crate::scenario::world_views::write_world(|world| {
        let u = world.units_mut().get_mut(f.soldier_id).unwrap();
        u.unit.mResourceAmount = 300;
        u.unit.mResourceType = 4;
        u.complex.mFlightTime = 43;
        u.complex.mGarrisonCount = 2;
        u.complex.mAmmunition = 17;
        u.physical_model.scale = 1.25;
        u.complex.mReloadTimer = 5;
        u.complex.mRottingAwayTime = 8;
        u.complex.mIsBuilt = true;
        u.complex.mIsAnimationPaused = true;
        u.complex.mUnitVariables = vec![-8, 16];
        u.push_owned_goal_queue(Box::default());
        u.push_owned_goal_queue(Box::new(crate::units::goals::EeUnitsGoalQueue {
            goals: vec![0, f.goal],
            ..Default::default()
        }));
    });
    let mut w = Table { seed: 13, ..Default::default() };
    w.links.insert(unit, (0xfabcde01, 0));
    unit_change(&mut w, ChangeTarget::Unit(unit), &[1, 2, 3, 4, 5, 6, 7], 11, 0);
    assert_eq!(w.committed[0].tag, u32::from_le_bytes(*b"SMCU"));
    assert_eq!(
        words(&w.committed[0]),
        [
            0,
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            11,
            13,
            1,
            0x01000002,
            0xfabcde01,
            90,
            300,
            4,
            0,
            1,
            43,
            2,
            17,
            1.25f32.to_bits(),
            5,
            (-2i32) as u32,
            8,
            3,
            (-8i32) as u32,
            16,
            5000,
            2,
            0,
            2
        ]
    );
}
