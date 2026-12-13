//! The scenario capture records over a table world: each record's bytes as the C++ wrote them.

use std::collections::HashMap;

use super::*;
use crate::app::capture_record::Record;

/// A world of answers by (op, p, a); unknown reads answer 0. Saves write their element's address into the file.
#[derive(Default)]
struct Table {
    committed: Vec<Record>,
    session: CaptureSession,
    answers: HashMap<(u32, u64, i64), i64>,
    floats: HashMap<(u32, u64), f32>,
    texts: HashMap<(u32, u64, i64), Vec<u8>>,
    reads: Vec<u32>,
    made: usize,
    freed: usize,
}

impl Table {
    fn set(&mut self, op: u32, p: u64, a: i64, v: i64) {
        self.answers.insert((op, p, a), v);
    }
    fn text(&mut self, op: u32, p: u64, t: &str) {
        self.texts.insert((op, p, 0), t.as_bytes().to_vec());
    }
}

impl CaptureWorld for Table {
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

    fn save_file(&mut self, kind: CaptureSave, object: u64, file: &mut EeFsMemFileObj, _: EeScenarioCapVersion) -> i64 {
        self.reads.push(kind as u32);
        file.state_mut().write(&object.to_le_bytes());
        0
    }

    fn read(&mut self, op: u32, p: u64, a: i64, _: i64) -> i64 {
        self.reads.push(op);
        *self.answers.get(&(op, p, a)).unwrap_or(&0)
    }
    fn readf(&mut self, op: u32, p: u64) -> f32 {
        *self.floats.get(&(op, p)).unwrap_or(&0.0)
    }
    fn text_bytes(&mut self, query: CaptureText) -> Option<Vec<u8>> {
        let (op, p, a) = match query {
            CaptureText::ConditionChat(p) => (EE_SCENARIO_CAP_CONDITION_CHAT, p, 0),
            CaptureText::LastChat(p) => (EE_SCENARIO_CAP_LAST_CHAT, p, 0),
            CaptureText::UnitName(p) => (EE_SCENARIO_CAP_UNIT_NAME, p, 0),
            CaptureText::MediaSection(p, a) => (EE_SCENARIO_CAP_MEDIA_SECTION, p, a),
        };
        self.reads.push(op);
        self.texts.get(&(op, p, a)).cloned()
    }
    fn location(&mut self, _complex: u64) -> [f32; 16] {
        [0.0; 16]
    }
    fn upgrade_fields(&mut self, _upgrade: u64) -> EeUnitsUnitClassUpgradeFields {
        EeUnitsUnitClassUpgradeFields::default()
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
    let cid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_CONDITIONS).unwrap();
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
    w.text(EE_SCENARIO_CAP_CONDITION_CHAT, c, "hello");
    let mid = crate::scenario::store::new_manager();
    crate::scenario::store::with_manager_mut(mid, |m| m.fields.mTime = 1.5);
    w.set(EE_SCENARIO_CAP_MANAGER, 0, 0, mid.to_raw() as i64);
    w.text(EE_SCENARIO_CAP_LAST_CHAT, mid.to_raw(), "Hello there");
    w.set(EE_SCENARIO_CAP_SEED, 0, 0, 77);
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
    let cid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_CONDITIONS).unwrap();
    crate::scenario::store::with_condition_mut(cid, |c| c.mFields = EeScenarioConditionFields::default());
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_element(cid);
    let r = &w.committed;
    let d = &r[0].data;
    assert_eq!(u64::from_le_bytes(d[68..76].try_into().unwrap()), FNV_BASIS); // a null chat text
    assert_eq!(u64::from_le_bytes(d[76..84].try_into().unwrap()), 0);
    assert!(!w.reads.contains(&EE_SCENARIO_CAP_LAST_CHAT));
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
    let mut w = Table::default();
    w.set(EE_SCENARIO_CAP_NUM_PLAYERS, 0, 0, 8);
    w.set(EE_SCENARIO_CAP_SEED, 0, 0, 23);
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
    let oid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_OBJECTS).unwrap();
    crate::scenario::store::with_object_mut(oid, |o| {
        o.mFields = EeScenarioObjectFields { mOwner: 4, mIsDynamic: true, ..Default::default() };
    });
    let o = oid.to_raw();
    w.set(EE_SCENARIO_CAP_OBJECT_UNITS, o, 0, 2);
    w.set(EE_SCENARIO_CAP_OBJECT_UNIT, o, 0, 7);
    w.set(EE_SCENARIO_CAP_OBJECT_UNIT, o, 1, 8);
    w.set(EE_SCENARIO_CAP_MANAGER, 0, 0, 0x200);
    w.set(EE_SCENARIO_CAP_OBJECTS, 0x200, 0, 3);
    w.set(EE_SCENARIO_CAP_OBJECT_AT, 0x200, 2, o as i64);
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
    w.set(EE_SCENARIO_CAP_TRIGGERS, 0x200, 0, 2);
    w.set(EE_SCENARIO_CAP_TRIGGER_AT, 0x200, 0, 0x41);
    w.set(EE_SCENARIO_CAP_TRIGGER_AT, 0x200, 1, 0x42);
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
    let eid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_EFFECTS).unwrap();
    crate::scenario::store::with_effect_mut(eid, |e| {
        e.mFields = EeScenarioEffectFields { mID: 6, ..Default::default() };
    });
    w.set(EE_SCENARIO_CAP_MANAGER, 0, 0, 0x200);
    w.set(EE_SCENARIO_CAP_LAST_SUM, 0, 0, 1234);
    w.set(EE_SCENARIO_CAP_FIRST_UNIT, 0, 0, 0x60);
    w.set(EE_SCENARIO_CAP_NEXT_UNIT, 0x60, 0, 0x61);
    w.set(EE_SCENARIO_CAP_UNIT_CHECKSUM, 0x60, 0, 10);
    w.set(EE_SCENARIO_CAP_UNIT_CHECKSUM, 0x61, 0, 20);
    w.floats.insert((EE_SCENARIO_CAP_GAME_SPEED, 0), 2.0);
    effect_world(&mut w, eid.to_raw(), 0);
    let r = &w.committed;
    assert_eq!(r[0].tag, u32::from_le_bytes(*b"SMEW"));
    let set = w.reads.iter().position(|&o| o == EE_SCENARIO_CAP_SET_LAST_SUM).unwrap();
    assert!(set > w.reads.iter().position(|&o| o == EE_SCENARIO_CAP_SUM).unwrap());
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
    w.set(EE_SCENARIO_CAP_TIMED, mid.to_raw(), 0, mid.to_raw() as i64);
    w.session.rounds = 118;
    update(&mut w, mid.to_raw(), true, 0);
    update(&mut w, mid.to_raw(), true, 0);
    crate::scenario::store::remove_manager(mid);
    let tags: Vec<u32> = w.committed.iter().map(|r| r.tag).collect();
    let (up, sv) = (u32::from_le_bytes(*b"SMUP"), u32::from_le_bytes(*b"SMSV"));
    assert_eq!(tags, vec![up, sv, up]);
}

// ---- the records read the scenario store by the element's id: no world read answers a record, so a list's id is
// never taken for an address (the retired `EE_SCENARIO_CAP_*_FIELDS` reads: manager 50, condition 60, trigger 62,
// object 65, effect 68)

const RETIRED_RECORD_READS: [u32; 5] = [50, 60, 62, 65, 68];

fn no_record_reads(w: &Table) {
    assert!(
        w.reads.iter().all(|op| !RETIRED_RECORD_READS.contains(op)),
        "a record read through the world: {:?}",
        w.reads
    );
}

#[test]
fn the_manager_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_CONDITIONS).unwrap();
    let mid = crate::scenario::store::new_manager();
    crate::scenario::store::with_manager_mut(mid, |m| m.fields.mTime = 2.5);
    w.set(EE_SCENARIO_CAP_MANAGER, 0, 0, mid.to_raw() as i64);
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_manager(mid);
    crate::scenario::store::remove_element(cid);
    let d = &w.committed[0].data;
    assert_eq!(f32::from_le_bytes(d[84..88].try_into().unwrap()), 2.5);
    no_record_reads(&w);
}

#[test]
fn the_condition_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let cid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_CONDITIONS).unwrap();
    crate::scenario::store::with_condition_mut(cid, |c| {
        c.mFields = EeScenarioConditionFields { mID: 41, mType: 2, ..Default::default() };
    });
    condition(&mut w, cid.to_raw(), false, 0);
    crate::scenario::store::remove_element(cid);
    assert_eq!(&words(&w.committed[0])[..2], &[41, 2]);
    no_record_reads(&w);
}

#[test]
fn the_trigger_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let tid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_TRIGGERS).unwrap();
    crate::scenario::store::with_trigger_mut(tid, |t| {
        t.mFields = EeScenarioTriggerFields { mID: 23, mIsOn: true, mConditionStartTime: 900, ..Default::default() };
    });
    let before = trigger_before(tid.to_raw());
    assert_eq!(before, EeScenarioCapTriggerBefore { mIsOn: true, mHasFired: false, mStart: 900 });
    trigger(&mut w, tid.to_raw(), &before, 0.0, 0);
    crate::scenario::store::remove_element(tid);
    assert_eq!(words(&w.committed[0])[0], 23);
    no_record_reads(&w);
    // a trigger gone from the store reads as the empty record
    assert_eq!(trigger_before(tid.to_raw()), EeScenarioCapTriggerBefore::default());
}

#[test]
fn the_object_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let oid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_OBJECTS).unwrap();
    crate::scenario::store::with_object_mut(oid, |o| {
        o.mFields = EeScenarioObjectFields { mL64: 12, mOwner: 3, ..Default::default() };
    });
    let before = object_begin(&mut w, oid.to_raw());
    object_end(&mut w, oid.to_raw(), false, false, &before);
    crate::scenario::store::remove_element(oid);
    assert_eq!(words(&w.committed[0])[1..3], [12, 3]);
    no_record_reads(&w);
}

#[test]
fn the_effect_record_is_read_in_the_store_by_id() {
    let mut w = Table::default();
    let eid = crate::scenario::store::new_element(crate::scenario::lists::EE_SCENARIO_LIST_EFFECTS).unwrap();
    crate::scenario::store::with_effect_mut(eid, |e| {
        e.mFields = EeScenarioEffectFields { mID: 17, ..Default::default() };
    });
    w.set(EE_SCENARIO_CAP_MANAGER, 0, 0, 0x200);
    effect_world(&mut w, eid.to_raw(), 0);
    crate::scenario::store::remove_element(eid);
    assert_eq!(words(&w.committed[0])[0], 17);
    no_record_reads(&w);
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
