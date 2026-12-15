use std::collections::VecDeque;

use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trace {
    ConstructionPush,
    HerdsResize,
    OffmapResize,
    PatrolClear,
    PatrolSave,
    SetGoalCounter,
    StorePlayerTable,
    TechDelete,
    UnitLoad,
    UnitSave,
    UnitStandin,
    UpgradeDummyDelete,
    UpgradeDummyNew,
    UpgradeLoad,
    WonderPush,
    WondersClear,
}

/// One value in the mock file: the primitives by their overload, a C++ part's record by its name and index.
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    U(i64),
    L(i64),
    F(u32),
    B(bool),
    Obj(&'static str, i64),
}

/// A player's C++ side over a token file: saves append, loads consume (a read past the end fails with 5 and keeps
/// the old value, as the 4-byte adapters do).
#[derive(Default)]
struct Mock {
    out: Vec<Tok>,
    input: VecDeque<Tok>,
    reads_tried: usize,
    /// the load's object operations and pushes, in order
    log: Vec<(Trace, u32, i64)>,
    // the save's C++ parts
    upgrades: Vec<bool>,
    patrols: Vec<u8>,
    tech: bool,
    goal_counter: i64,
    queued: Vec<(i64, f32)>,
    constructions: Vec<i64>,
    herds: usize,
    offmap: usize,
    wonders: Vec<i64>,
    // the load's queued map
    queued_loaded: Vec<(i64, f32)>,
}

impl Mock {
    fn read(&mut self) -> Option<Tok> {
        self.reads_tried += 1;
        self.input.pop_front()
    }
    fn obj(&mut self, name: &'static str, index: i64) -> i32 {
        match self.read() {
            Some(Tok::Obj(n, i)) => {
                assert_eq!((n, i), (name, index), "the part's record");
                0
            }
            Some(t) => panic!("{name} {index}: read {t:?}"),
            None => 5,
        }
    }
}

impl PlayerSaveHost for Mock {
    fn read_ulong(&mut self, v: &mut u32) -> i32 {
        match self.read() {
            Some(Tok::U(x) | Tok::L(x)) => {
                *v = x as u32;
                OK
            }
            Some(t) => panic!("wrong token {t:?}"),
            None => 5,
        }
    }
    fn write_ulong(&mut self, v: u32) -> i32 {
        self.out.push(Tok::U(i64::from(v)));
        OK
    }
    fn read_long(&mut self, v: &mut i32) -> i32 {
        match self.read() {
            Some(Tok::U(x) | Tok::L(x)) => {
                *v = x as i32;
                OK
            }
            Some(t) => panic!("wrong token {t:?}"),
            None => 5,
        }
    }
    fn write_long(&mut self, v: i32) -> i32 {
        self.out.push(Tok::L(i64::from(v)));
        OK
    }
    fn read_float(&mut self, v: &mut f32) -> i32 {
        match self.read() {
            Some(Tok::F(x)) => {
                *v = f32::from_bits(x);
                OK
            }
            Some(t) => panic!("wrong token {t:?}"),
            None => 5,
        }
    }
    fn write_float(&mut self, v: f32) -> i32 {
        self.out.push(Tok::F(v.to_bits()));
        OK
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        match self.read() {
            Some(Tok::B(x)) => {
                *v = x;
                OK
            }
            Some(t) => panic!("wrong token {t:?}"),
            None => 5,
        }
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        self.out.push(Tok::B(v));
        OK
    }
}
impl PlayerArchive for Mock {
    fn load_saved_groups(&mut self) -> i32 {
        self.obj("saved groups", 0)
    }
    fn save_saved_groups(&mut self) -> i32 {
        self.out.push(Tok::Obj("saved groups", 0));
        OK
    }
    fn load_rts(&mut self) -> i32 {
        self.obj("rts", 0)
    }
    fn save_rts(&mut self) -> i32 {
        self.out.push(Tok::Obj("rts", 0));
        OK
    }
    fn load_air(&mut self, index: u32) -> i32 {
        self.obj("air", i64::from(index))
    }
    fn save_air(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("air", i64::from(index)));
        OK
    }
    fn load_active(&mut self) -> i32 {
        self.obj("active", 0)
    }
    fn save_active(&mut self) -> i32 {
        self.out.push(Tok::Obj("active", 0));
        OK
    }
    fn load_civ(&mut self) -> i32 {
        self.obj("civ", 0)
    }
    fn save_civ(&mut self) -> i32 {
        self.out.push(Tok::Obj("civ", 0));
        OK
    }
    fn load_group(&mut self, index: u32) -> i32 {
        self.obj("group", i64::from(index))
    }
    fn save_group(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("group", i64::from(index)));
        OK
    }
    fn load_civfile(&mut self) -> i32 {
        self.obj("civ file", 0)
    }
    fn save_civfile(&mut self) -> i32 {
        self.out.push(Tok::Obj("civ file", 0));
        OK
    }
    fn load_events(&mut self) -> i32 {
        self.obj("events", 0)
    }
    fn save_events(&mut self) -> i32 {
        self.out.push(Tok::Obj("events", 0));
        OK
    }
    fn load_herd(&mut self, index: u32) -> i32 {
        self.obj("herd", i64::from(index))
    }
    fn save_herd(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("herd", i64::from(index)));
        OK
    }
    fn load_offmap(&mut self, index: u32) -> i32 {
        self.obj("off map", i64::from(index))
    }
    fn save_offmap(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("off map", i64::from(index)));
        OK
    }
    fn begin_upgrades(&mut self, line: u32) {
        self.log.push((Trace::UpgradeDummyNew, line, 0));
    }
    fn end_upgrades(&mut self) {
        self.log.push((Trace::UpgradeDummyDelete, 0, 0));
    }
    fn load_upgrade(&mut self, index: u32) -> i32 {
        self.log.push((Trace::UpgradeLoad, 0, i64::from(index)));
        self.obj("upgrade", i64::from(index))
    }
    fn upgrade_slots(&mut self) -> usize {
        self.upgrades.len()
    }
    fn has_upgrade(&mut self, index: u32) -> bool {
        self.upgrades[index as usize]
    }
    fn save_upgrade(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("upgrade", i64::from(index)));
        OK
    }
    type Technology = ();
    fn tech_header(&mut self) -> (u32, Option<Self::Technology>) {
        (self.goal_counter as u32, self.tech.then_some(()))
    }
    fn reset_tech(&mut self, goal_counter: Option<u32>) {
        if let Some(value) = goal_counter {
            self.log.push((Trace::SetGoalCounter, 0, value as i64));
        }
        self.log.push((Trace::TechDelete, 0, 0));
    }
    type TreeGame = ();
    fn load_tech(&mut self, (): Self::TreeGame) -> i32 {
        self.obj("tech", 0)
    }
    fn save_tech(&mut self, _tree: Self::Technology) -> i32 {
        self.out.push(Tok::Obj("tech", 0));
        OK
    }
    fn store_player_table(&mut self, rec: &mut Rec<'_>, enemies: [u32; 17], send_chat: [bool; 17]) {
        let mut saved = rec.get();
        saved.mEnemies = enemies;
        saved.mSendChatMessage = send_chat;
        rec.put(&saved);
        self.log.push((Trace::StorePlayerTable, 0, 0));
    }
    fn clear_patrols(&mut self) {
        self.log.push((Trace::PatrolClear, 0, 0));
    }
    fn load_patrol(&mut self) -> i32 {
        self.obj("patrol", -1)
    }
    fn patrols(&mut self) -> Vec<PatrolSave> {
        self.patrols
            .iter()
            .enumerate()
            .filter(|&(_, &kind)| kind != 0)
            .map(|(index, &kind)| PatrolSave {
                fields: crate::units::patrol_group::GroupFields {
                    id: index as u32,
                    is_town_patrol: kind == 1,
                    is_loop: false,
                },
                ..Default::default()
            })
            .collect()
    }
    fn save_patrol(&mut self, patrol: PatrolSave) -> i32 {
        self.log.push((Trace::PatrolSave, patrol.fields.id, 0));
        self.out.push(Tok::Obj("patrol", -1));
        OK
    }
    fn construction_count(&mut self) -> u32 {
        self.constructions.len() as u32
    }
    fn wonder_count(&mut self) -> u32 {
        self.wonders.len() as u32
    }
    fn herd_count(&mut self) -> u32 {
        self.herds as u32
    }
    fn construction_id(&mut self, index: u32) -> u32 {
        self.constructions[index as usize] as u32
    }
    fn push_construction(&mut self, value: i32) {
        self.log.push((Trace::ConstructionPush, 0, value as i64));
    }
    fn wonder_id(&mut self, index: u32) -> u32 {
        self.wonders[index as usize] as u32
    }
    fn push_wonder(&mut self, value: i32) {
        self.log.push((Trace::WonderPush, 0, value as i64));
    }
    fn clear_wonders(&mut self) {
        self.log.push((Trace::WondersClear, 0, 0));
    }
    fn resize_herds(&mut self, value: u32) {
        self.log.push((Trace::HerdsResize, 0, value as i64));
    }
    fn resize_off_map(&mut self, value: u32) {
        self.log.push((Trace::OffmapResize, 0, value as i64));
    }
    fn offmap_count(&mut self) -> u32 {
        self.offmap as u32
    }
    fn load_queue(&mut self, id: u32) -> i32 {
        let id = i64::from(id);
        if !self.queued_loaded.iter().any(|e| e.0 == id) {
            self.queued_loaded.push((id, 0.0));
        }
        let idx = self.queued_loaded.iter().position(|e| e.0 == id).unwrap();
        let mut first = self.queued_loaded[idx].1;
        let r = self.read_float(&mut first);
        self.queued_loaded[idx].1 = first;
        if r != OK {
            return r;
        }
        self.obj("queued list", id)
    }
    fn queue_len(&mut self) -> u32 {
        self.queued.len() as u32
    }
    fn queue_entry(&mut self, index: u32) -> (u32, f32) {
        let (id, value) = self.queued[index as usize];
        (id as u32, value)
    }
    fn save_queue_list(&mut self, index: u32) -> i32 {
        self.out.push(Tok::Obj("queued list", self.queued[index as usize].0));
        OK
    }
}
/// A record with every field distinct.
fn sample() -> EeUnitsPlayerSaved {
    let mut s = EeUnitsPlayerSaved::default();
    for (i, v) in s.mScenarioVariables.iter_mut().enumerate() {
        *v = 100 + i as u32;
    }
    for (i, v) in s.mEnemies.iter_mut().enumerate() {
        *v = (i % 2) as u32;
    }
    for (i, v) in s.mTributes.iter_mut().enumerate() {
        *v = 200 + i as u32;
    }
    for (i, v) in s.mResourceCaps.iter_mut().enumerate() {
        *v = -300 - i as i32;
    }
    for (i, v) in s.mResourceTrade.iter_mut().enumerate() {
        *v = 400 + i as i32;
    }
    for (i, v) in s.mInsuranceRefunds.iter_mut().enumerate() {
        *v = 500 + i as i32;
    }
    for (i, v) in s.mSendChatMessage.iter_mut().enumerate() {
        *v = i % 3 == 0;
    }
    s.mChatType = 2;
    s.mCombatState = 1;
    s.mGameResult = 3;
    s.mFreeUnitCounter = 7;
    s.mFreeUnitInterval = 8;
    s.mPopLimit = 200;
    s.mPopulationCount = 61;
    s.mEndOfGameCount = 59;
    s.mNumCapitols = 1;
    s.mNumVitalBuildings = 4;
    s.mHighGroundBonus = 0.25;
    s.mHealTimer = 1.5;
    s.mSharedLOS = true;
    s.mCivilizationChosen = true;
    s.mCivUpgradesPurchased = true;
    s
}

fn save_host() -> Mock {
    Mock {
        upgrades: vec![true, false, true, true, false],
        patrols: vec![2, 1, 0, 2],
        tech: true,
        goal_counter: 4242,
        queued: vec![(5, 0.5), (9, 2.0)],
        constructions: vec![31, 33],
        herds: 2,
        offmap: 1,
        wonders: vec![71, 72],
        ..Default::default()
    }
}

fn saved(major: u32, minor: u32, record: &EeUnitsPlayerSaved) -> (Vec<Tok>, Mock) {
    let mut rec = *record;
    let mut h = save_host();
    // SAFETY: a local record
    let r = save(&mut h, Rec::new(&mut rec), major, minor);
    assert_eq!(r, 0);
    assert_eq!(rec, *record, "a save leaves the record");
    (h.out.clone(), h)
}

fn loaded(major: u32, minor: u32, file: &[Tok], start: EeUnitsPlayerSaved) -> (i32, EeUnitsPlayerSaved, Mock) {
    let mut rec = start;
    let mut h = Mock { input: file.iter().cloned().collect(), ..Default::default() };
    // SAFETY: a local record
    let r = load(&mut h, Rec::new(&mut rec), major, minor, ());
    (r, rec, h)
}

#[test]
fn save_writes_the_original_order() {
    let (file, h) = saved(0, 280, &sample());
    let u = |v: i64| Tok::U(v);
    // the scenario variables, the upgrades' count and version, the present upgrades by index
    let mut head: Vec<Tok> = (100..110).map(u).collect();
    head.extend([u(3), u(0x10)]);
    for i in [0, 2, 3] {
        head.extend([u(i), Tok::Obj("upgrade", i)]);
    }
    head.extend([Tok::Obj("rts", 0), u(4242), Tok::B(true), Tok::Obj("tech", 0), Tok::L(200), u(7)]);
    head.extend((0..7).map(|i| Tok::L(-300 - i)));
    // 0.254 on: every patrol group, the towns' too, in order
    head.extend([u(3), Tok::Obj("patrol", -1), Tok::Obj("patrol", -1), Tok::Obj("patrol", -1)]);
    head.extend([Tok::Obj("saved groups", 0), Tok::L(61), Tok::L(59)]);
    assert_eq!(&file[..head.len()], &head[..]);
    let patrols: Vec<u32> = h.log.iter().filter(|e| e.0 == Trace::PatrolSave).map(|e| e.1).collect();
    assert_eq!(patrols, [0, 1, 3]);
    // the tail: off map, wonders, the free units, the trade and refunds, the vital buildings, the interval
    let mut tail = vec![u(1), Tok::Obj("off map", 0), u(2), u(71), u(72), u(7)];
    tail.extend((0..5).map(|i| Tok::L(400 + i)));
    tail.extend((0..5).map(|i| Tok::L(500 + i)));
    tail.extend([Tok::L(4), u(8)]);
    assert_eq!(&file[file.len() - tail.len()..], &tail[..]);
    // the queued improvements by key, the construction sites, the herds, the tributes' 2 x 5
    let at = |t: &Tok| file.iter().position(|x| x == t).unwrap();
    let q = at(&Tok::Obj("civ file", 0));
    assert_eq!(
        &file[q + 1..q + 12],
        &[
            u(2),
            u(5),
            Tok::F(0.5f32.to_bits()),
            Tok::Obj("queued list", 5),
            u(9),
            Tok::F(2.0f32.to_bits()),
            Tok::Obj("queued list", 9),
            u(2),
            u(31),
            u(33),
            u(2)
        ]
    );
    let t = at(&Tok::Obj("herd", 1));
    assert_eq!(&file[t + 1..t + 3], &[u(2), u(5)]);
    assert_eq!(&file[t + 3..t + 13], &(200..210).map(u).collect::<Vec<_>>()[..]);
}

#[test]
fn an_old_save_leaves_the_towns_patrols_out_and_writes_backwards() {
    let (file, h) = saved(0, 253, &sample());
    let patrols: Vec<u32> = h.log.iter().filter(|e| e.0 == Trace::PatrolSave).map(|e| e.1).collect();
    assert_eq!(patrols, [3, 0]);
    let caps = file.iter().position(|x| *x == Tok::L(-306)).unwrap();
    assert_eq!(file[caps + 1], Tok::U(2));
}

#[test]
fn load_reads_back_what_save_wrote() {
    let record = sample();
    let (file, _) = saved(0, 280, &record);
    let (r, got, h) = loaded(0, 280, &file, EeUnitsPlayerSaved::default());
    assert_eq!(r, 0);
    assert!(h.input.is_empty(), "every value read: {:?}", h.input);
    // mNumCapitols is read and dropped
    assert_eq!(got, EeUnitsPlayerSaved { mNumCapitols: 0, ..record });
    assert_eq!(h.queued_loaded, [(5, 0.5), (9, 2.0)]);
    let pushes = |op: Trace| -> Vec<i64> { h.log.iter().filter(|e| e.0 == op).map(|e| e.2).collect() };
    assert_eq!(pushes(Trace::UpgradeLoad), [0, 2, 3]);
    assert_eq!(pushes(Trace::SetGoalCounter), [4242]);
    assert_eq!(pushes(Trace::ConstructionPush), [31, 33]);
    assert_eq!(pushes(Trace::HerdsResize), [2]);
    assert_eq!(pushes(Trace::OffmapResize), [1]);
    assert_eq!(pushes(Trace::WonderPush), [71, 72]);
    assert!(pushes(Trace::WondersClear).is_empty());
    assert_eq!(pushes(Trace::PatrolClear).len(), 1);
    // the diplomacy table goes to the store after the enemies, the tech tree is dropped before its read
    let order: Vec<Trace> = h.log.iter().map(|e| e.0).collect();
    let pos = |op: Trace| order.iter().position(|&o| o == op).unwrap();
    assert!(pos(Trace::UpgradeDummyNew) < pos(Trace::UpgradeLoad));
    assert!(pos(Trace::UpgradeDummyDelete) < pos(Trace::TechDelete));
    assert!(pos(Trace::StorePlayerTable) < pos(Trace::ConstructionPush));
}

#[test]
fn each_era_stops_where_its_body_ended() {
    let (file, _) = saved(0, 280, &sample());
    let mut left = Vec::new();
    for (minor, line, clear) in
        [(0xd6, 4282, false), (0xe0, 4610, false), (0xe1, 4960, true), (0xe7, 4960, false), (0xe8, 5331, false)]
    {
        let (_, got, h) = loaded(0, minor, &file, EeUnitsPlayerSaved { mFreeUnitCounter: 99, ..Default::default() });
        let dummy = h.log.iter().find(|e| e.0 == Trace::UpgradeDummyNew).unwrap();
        assert_eq!(dummy.1, line, "minor {minor:#x}: the era's assertion line");
        assert_eq!(h.log.iter().any(|e| e.0 == Trace::WondersClear), clear, "minor {minor:#x}");
        assert_eq!(got.mFreeUnitCounter, if minor == 0xe8 { 0 } else { 99 }, "minor {minor:#x}");
        left.push(h.input.len());
    }
    // era 1 leaves the off-map units, the wonders and era 4's words; era 2 the wonders and era 4's; 0xe8 sets the
    // free-unit counter without its word and reads no trade, refunds, vital buildings or interval (from 0xf1, 0xf2,
    // 0xf5, 0xf6)
    assert_eq!(left, [18, 16, 13, 13, 13]);
    for (minor, rest) in [(0xe9, 12), (0xf1, 7), (0xf2, 2), (0xf5, 1), (0xf6, 0)] {
        let (_, _, h) = loaded(0, minor, &file, EeUnitsPlayerSaved::default());
        assert_eq!(h.input.len(), rest, "minor {minor:#x}");
    }
    let (_, _, h) = loaded(1, 0, &file, EeUnitsPlayerSaved::default());
    assert!(h.input.is_empty(), "a later major reads everything");
}

#[test]
fn a_short_file_keeps_the_old_values_and_the_ignored_results() {
    let record = sample();
    let (file, _) = saved(0, 280, &record);
    // only three scenario variables
    let start = EeUnitsPlayerSaved { mScenarioVariables: [7; 10], mPopLimit: 11, ..Default::default() };
    let (r, got, h) = loaded(0, 280, &file[..3], start);
    assert_eq!(r, 5);
    assert_eq!(got.mScenarioVariables, [100, 101, 102, 7, 7, 7, 7, 7, 7, 7]);
    assert_eq!(got.mPopLimit, 11);
    // the upgrades' count and version, the goal counter, the tech flag, the saved groups, the population, the
    // end-of-game count, and era 4's free-unit counter: the reads the original makes whatever came before
    assert_eq!(h.reads_tried, 4 + 2 + 1 + 1 + 1 + 1 + 1 + 1 + 1);
    assert!(h.log.iter().any(|e| e.0 == Trace::StorePlayerTable));
}

#[test]
fn a_failed_id_read_goes_on_to_the_next_queued_entry() {
    let (file, _) = saved(0, 280, &sample());
    let q = file.iter().position(|x| *x == Tok::Obj("civ file", 0)).unwrap();
    // the count says 2: the file ends after it; both entries try their id (then era 4's free-unit counter)
    let (r, _, h) = loaded(0, 280, &file[..q + 2], EeUnitsPlayerSaved::default());
    assert_eq!(r, 5);
    assert_eq!(h.reads_tried - (q + 2), 3);
}

#[test]
fn counts_past_the_arrays_read_into_a_scratch_word() {
    // 9 resource caps, then 3 x 5 tributes: no panic, the extra words skipped, the arrays filled
    let (file, _) = saved(0, 280, &sample());
    let caps = file.iter().position(|x| *x == Tok::U(7)).unwrap();
    let mut long = file[..caps].to_vec();
    long.push(Tok::U(9));
    long.extend((0..9).map(|i| Tok::L(i + 1)));
    let rest = &file[caps + 8..];
    let t = rest.iter().position(|x| *x == Tok::Obj("herd", 1)).unwrap();
    long.extend_from_slice(&rest[..t + 1]);
    long.extend([Tok::L(3), Tok::L(5)]);
    long.extend((0..15).map(|i| Tok::U(1000 + i)));
    long.extend_from_slice(&rest[t + 13..]);
    let (r, got, h) = loaded(0, 0xe8, &long, EeUnitsPlayerSaved::default());
    assert_eq!(r, 0);
    assert_eq!(got.mResourceCaps, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(got.mTributes, [1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1009]);
    // the free-unit counter's word on (0xe8 reads none)
    assert_eq!(h.input.len(), 13);
}

/// A unit's load and save: a file of words, the class fit, the calls made.
#[derive(Default)]
struct UnitIo {
    words: VecDeque<i64>,
    out: Vec<i64>,
    fits: bool,
    kind: (i64, bool, bool),
    log: Vec<(Trace, i64, u8)>,
}

impl PlayerSaveHost for UnitIo {
    fn read_ulong(&mut self, v: &mut u32) -> i32 {
        let Some(x) = self.words.pop_front() else {
            return 5;
        };
        *v = x as u32;
        OK
    }
    fn write_ulong(&mut self, v: u32) -> i32 {
        self.out.push(i64::from(v));
        OK
    }
    fn read_long(&mut self, _v: &mut i32) -> i32 {
        unreachable!()
    }
    fn write_long(&mut self, _v: i32) -> i32 {
        unreachable!()
    }
    fn read_float(&mut self, _v: &mut f32) -> i32 {
        unreachable!()
    }
    fn write_float(&mut self, _v: f32) -> i32 {
        unreachable!()
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        let Some(x) = self.words.pop_front() else {
            return 5;
        };
        *v = x != 0;
        OK
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        self.out.push(i64::from(v));
        OK
    }
}
impl UnitArchive for UnitIo {
    fn read_unit(&mut self, ty: u32, complex: bool) -> i32 {
        self.log.push((if self.fits { Trace::UnitLoad } else { Trace::UnitStandin }, i64::from(ty), u8::from(complex)));
        7
    }
    fn unit_kind(&self) -> (u32, bool, bool) {
        (self.kind.0 as u32, self.kind.1, self.kind.2)
    }
    fn write_unit(&mut self) -> i32 {
        self.log.push((Trace::UnitSave, 0, 0));
        7
    }
}
#[test]
fn stand_in_required_for_missing_class_or_incompatible_record() {
    assert!(!class_fits(None, false));
    assert!(class_fits(Some((5, 0)), false));
    assert!(!class_fits(Some((5, 0)), true));
    assert!(class_fits(Some((5, 1)), true));
    assert!(!class_fits(Some((TYPE_PATH_POINT, 0)), false));
    assert!(class_fits(Some((TYPE_PATH_POINT, 0)), true));
}
#[test]
fn a_unit_loads_into_its_class_or_a_stand_in_and_from_0_223_after_its_saved_flag() {
    let mut h = UnitIo { words: VecDeque::from([42, 1, 1]), fits: true, ..Default::default() };
    assert_eq!(load_unit(&mut h, 0, 0xe0), 7);
    assert_eq!(h.log, [(Trace::UnitLoad, 42, 1)]);
    // not saved: nothing more read
    let mut h = UnitIo { words: VecDeque::from([42, 0, 1]), ..Default::default() };
    assert_eq!(load_unit(&mut h, 0, 0xe0), 0);
    assert!(h.log.is_empty() && h.words.len() == 1);
    // before 0.223 no flag: the kind follows the type; a class that does not fit loads a stand-in
    let mut h = UnitIo { words: VecDeque::from([42, 0]), ..Default::default() };
    load_unit(&mut h, 0, 0xde);
    assert_eq!(h.log, [(Trace::UnitStandin, 42, 0)]);
    // a short file: the read's error
    let mut h = UnitIo { words: VecDeque::from([42]), ..Default::default() };
    assert_eq!(load_unit(&mut h, 0, 0xe0), 5);
}

#[test]
fn a_path_point_is_saved_as_its_type_only_before_the_live_state() {
    let mut h = UnitIo { kind: (5, false, true), ..Default::default() };
    assert_eq!(save_unit(&mut h, 0, 0xe0), 7);
    assert_eq!(h.out, [5, 1, 1]);
    let mut h = UnitIo { kind: (9, true, false), ..Default::default() };
    assert_eq!(save_unit(&mut h, 0, 0xe0), 0);
    assert_eq!(h.out, [9, 0]);
    assert!(h.log.is_empty());
    let mut h = UnitIo { kind: (9, true, false), ..Default::default() };
    save_unit(&mut h, 0, 0x110);
    assert_eq!(h.out, [9, 1, 0]);
}

#[test]
fn upgrade_fallback_uses_the_first_live_class_and_only_its_error_propagates() {
    assert_eq!(first_class(|i| [0, 0, 42, 45].get(i).copied()), Some(42));
    assert_eq!(first_class(|i| [0, 0].get(i).copied()), None);
    assert_eq!(
        read_upgrade(8, 42, |id| {
            assert_eq!(id, 8);
            5
        }),
        OK
    );
    assert_eq!(
        read_upgrade(0, 42, |id| {
            assert_eq!(id, 42);
            5
        }),
        5
    );
}

#[test]
fn patrol_load_releases_the_temporary_reference_even_on_error() {
    for status in [OK, 3] {
        let log = std::cell::RefCell::new(Vec::new());
        assert_eq!(finish_patrol(status, || log.borrow_mut().push("add"), || log.borrow_mut().push("release")), status);
        assert_eq!(log.into_inner(), if status == OK { vec!["add", "release"] } else { vec!["release"] });
    }
}

#[test]
fn tech_reset_on_failed_counter_read_preserves_counter_and_deletes_old_tree() {
    let (mut file, _) = saved(0, 280, &sample());
    file.truncate(file.iter().position(|t| *t == Tok::U(4242)).unwrap());
    let (_, _, h) = loaded(0, 280, &file, EeUnitsPlayerSaved::default());
    assert!(!h.log.iter().any(|e| e.0 == Trace::SetGoalCounter));
    assert_eq!(h.log.iter().filter(|e| e.0 == Trace::TechDelete).count(), 1);
}

#[test]
fn archive_resolves_replaced_technology_tree_after_copy() {
    use crate::units::player::PlayerQuery;
    let mut world = crate::World::new();
    let player = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    let old = world.tech_mut().new_tree();
    let new = world.tech_mut().new_tree();
    world.player_by_handle_mut(player).unwrap().objects.mTechnologies = Some(old);
    for goal_counter in [Some(0x8fff_ffff), None] {
        assert_eq!(ArchiveTree::BeforeDelete { player, goal_counter }.resolve(&mut world), Some(old));
        assert_eq!(world.goal_counter(), 0x8fff_ffff);
    }
    let saved = SavedTree.read(&world, player);
    let p = world.player_by_handle_mut(player).unwrap();
    p.objects.mTechnologies = Some(new);
    p.rts.mPlayerID = 12;
    assert_eq!(ArchiveTree::AfterCopy { player }.resolve(&mut world), Some(new));
    assert_eq!(saved, (0x8fff_ffff, Some(old)));
    assert_eq!(SavedTree.read(&world, player), (0x8fff_ffff, Some(new)));
    assert_eq!(SavedTree.read(&world, 0), (0x8fff_ffff, None));
    assert_eq!(world.tech().tree_fields(new).mPlayerIndex, 12);
    assert_ne!(world.tech().tree_fields(old).mPlayerIndex, 12);
}

#[test]
fn patrol_records_stay_with_the_saved_player_after_the_arena_changes() {
    use crate::units::patrol_group::new_group_in;
    use crate::units::player::PlayerQuery;
    use crate::units::player_lists::PlayerList;

    let mut world = crate::World::new();
    let first = new_group_in(world.patrol_groups_mut());
    let second = new_group_in(world.patrol_groups_mut());
    let mut owner = Box::new(crate::world::Player::new());
    owner.lists = Some(Box::default());
    owner.lists.as_mut().unwrap()[PlayerList::Patrols].extend([second, 0, first, second]);
    let player = world.register_unplaced_player(owner);
    let records = SavedPatrols.read(&world, player);
    world.patrol_groups_mut().clear();
    assert_eq!(records.iter().map(|route| route.fields.id).collect::<Vec<_>>(), [1, 0, 1]);
    assert!(records.iter().all(|route| route.next_id == 2 && route.ids.is_empty()));
}

#[test]
fn staged_player_record_uses_the_supplied_archive_owner() {
    struct Owner(std::sync::Mutex<crate::World>);
    impl crate::world::game_hooks::GameWorld for Owner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            f(&self.0.try_lock().unwrap());
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            f(&mut self.0.try_lock().unwrap());
        }
    }
    let mut world = crate::World::new();
    let player = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    let owner = Owner(std::sync::Mutex::new(world));
    let mut rec = Rec::Player(&owner, player);
    let mut row = rec.get();
    row.mPopulationCount = 23;
    rec.put(&row);
    assert_eq!(owner.0.try_lock().unwrap().player_by_handle(player).unwrap().saved.mPopulationCount, 23);
    owner.0.try_lock().unwrap().player_by_handle_mut(player).unwrap().saved.mPopulationCount = 51;
    assert_eq!(rec.get().mPopulationCount, 51);
}
