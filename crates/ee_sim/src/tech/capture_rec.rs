//! TEST ONLY: the tech tree's plain records of the simulation capture (ee/EETechCapture.h; was EETechCapture.cpp's
//! `EETechCaptureNode`, `Epoch`, `Tree`, `Cost`, `Rescale`, `EECalamityCapture` and the TRTE, EVUN and TNWK
//! collections): the node's, epoch's and tree's state from their Rust records, the records made of their arguments,
//! and the steps a ResearchToEpoch, an effect's unit walk and a tree walk collect before their record.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::cell::RefCell;
use std::sync::Mutex;

use crate::app::capture;
use crate::tech::civ::{self, CivRecord, EeTechCivEntry, EeTechCivPower, EeTechCivUpgrade};
use crate::tech::nodes::{EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields};

/// The bytes of a node's state ([`capture_node`])
pub const EE_TECH_CAPTURE_NODE_SIZE: u32 = 17 * 4;
/// The bytes an epoch adds to its node's state ([`ee_tech_capture_epoch`])
pub const EE_TECH_CAPTURE_EPOCH_SIZE: u32 = 3 * 4;
/// The bytes of a tree's state ([`capture_tree`])
pub const EE_TECH_CAPTURE_TREE_SIZE: u32 = 5 * 4;

pub(crate) fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

#[derive(Default)]
pub(crate) struct Bytes(pub(crate) Vec<u8>);

impl Bytes {
    pub(crate) fn i32(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&(v as i32).to_le_bytes());
        self
    }
    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub(crate) fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
}

/// A node's state: id, epoch, obsolete epoch, the flags (researched, obsolete, available, editor-obsoleted,
/// allowed), the research delay, the prerequisite flags (an epoch's are never set nor read: 0), the tree's
/// current/start/end epoch and epochs before wonders (-1 without a tree), the epoch count, the record's kind, its
/// flags (makes a unit, counts toward the epoch, available with the epoch, researched with it) and the four
/// prerequisites (-1 without a record).
pub(crate) fn node_bytes(
    node: &EeTechNodeFields,
    data: Option<&EeTechNodeDataFields>,
    tree: Option<&EeTechTreeFields>,
    epoch_count: i32,
) -> Bytes {
    let mut r = Bytes::default();
    r.i32(data.map_or(-1, |d| d.mID as i64)).i32(node.mEpoch as i64).i32(node.mObsoleteEpoch as i64);
    r.u32(
        node.mIsResearched as u32
            | (node.mIsObsolete as u32) << 1
            | (node.mIsAvailable as u32) << 2
            | (node.mScenEditorObsoleted as u32) << 3
            | (node.mIsAllowed as u32) << 4,
    );
    r.i32(node.mResearchDelay as i64);
    let is_epoch = data.is_some_and(|d| d.mID >= 0 && d.mID < epoch_count);
    r.u32(if is_epoch { 0 } else { node.mPrerequisiteFlags as u32 });
    match tree {
        Some(t) => r
            .i32(t.mCurrentEpoch as i64)
            .i32(t.mStartEpoch as i64)
            .i32(t.mEndEpoch as i64)
            .i32(t.mEpochsBeforeWonders as i64),
        None => r.i32(-1).i32(-1).i32(-1).i32(-1),
    };
    r.i32(epoch_count as i64);
    match data {
        Some(d) => r
            .i32(d.mKind as i64)
            .u32(
                d.mMakesUnit as u32
                    | (d.mCountsTowardEpoch as u32) << 1
                    | (d.mAvailableWithEpoch as u32) << 2
                    | (d.mResearchedWithEpoch as u32) << 3,
            )
            .i32(d.mPrerequisite1 as i64)
            .i32(d.mPrerequisite2 as i64)
            .i32(d.mPrerequisite3 as i64)
            .i32(d.mPrerequisite4 as i64),
        None => r.i32(-1).u32(0).i32(-1).i32(-1).i32(-1).i32(-1),
    };
    r
}

pub(crate) fn tree_bytes(tree: &EeTechTreeFields, player_index: i32) -> Bytes {
    let mut r = Bytes::default();
    r.i32(player_index as i64)
        .i32(tree.mCurrentEpoch as i64)
        .i32(tree.mStartEpoch as i64)
        .i32(tree.mEndEpoch as i64)
        .i32(tree.mEpochsBeforeWonders as i64);
    r
}

/// [`node_bytes`] ([`EE_TECH_CAPTURE_NODE_SIZE`] bytes): a node's state, its data's and its tree's.
pub fn capture_node(
    node: &EeTechNodeFields,
    data: Option<&EeTechNodeDataFields>,
    tree: Option<&EeTechTreeFields>,
    epoch_count: i32,
) -> Vec<u8> {
    node_bytes(node, data, tree, epoch_count).0
}

/// A tree's state ([`EE_TECH_CAPTURE_TREE_SIZE`] bytes): the player index, the current, start and end epoch, the
/// epochs before wonders.
pub fn capture_tree(tree: &EeTechTreeFields, player_index: i32) -> Vec<u8> {
    tree_bytes(tree, player_index).0
}

/// TCST: a node's (kind 0) or an epoch's (1) GetCost: the kind, the player index, the node's id, the tree's epoch
/// (-1 without a tree), the resource, the unit class, the scale and the cost.
#[allow(clippy::too_many_arguments)]
pub fn ee_tech_capture_cost(
    kind: i32,
    player_index: i32,
    id: i32,
    epoch: i32,
    resource: i32,
    unit_class: i32,
    scale: f32,
    cost: i32,
) {
    let mut r = Bytes::default();
    r.i32(kind as i64).i32(player_index as i64).i32(id as i64).i32(epoch as i64);
    r.i32(resource as i64).i32(unit_class as i64).f32(scale).i32(cost as i64);
    capture::commit(tag(b"TCST"), &r.0);
}

/// EVHP: one unit's hit points (0) or flight time (1) rescaled by an effect.
pub fn ee_tech_capture_rescale(what: i32, unit: u32, value: i32, old_maximum: u32, new_maximum: i32, amount: f32) {
    let mut r = Bytes::default();
    r.i32(what as i64).u32(unit as u32).i32(value as i64).u32(old_maximum as u32).i32(new_maximum as i64).f32(amount);
    capture::commit(tag(b"EVHP"), &r.0);
}

/// CALC: a calamity created (0 global, 1 location, 2 unit): class, caster, target, x, y, player, result.
#[allow(clippy::too_many_arguments)]
pub fn ee_tech_capture_calamity(
    kind: i32,
    class: u32,
    caster: u32,
    target: u32,
    x: i32,
    y: i32,
    player: u32,
    result: bool,
) {
    let mut r = Bytes::default();
    r.i32(kind as i64).u32(class as u32).u32(caster as u32).u32(target as u32);
    r.i32(x as i64).i32(y as i64).u32(player as u32).u32(result as u32);
    capture::commit(tag(b"CALC"), &r.0);
}

// ---- the collections: TRTE's epoch steps, EVUN's units, TNWK's walks (per thread: the media loader asks too)

static EPOCH_STEPS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static UNIT_STEPS: Mutex<(Vec<u8>, u32)> = Mutex::new((Vec::new(), 0));

thread_local! {
    static WALKS: RefCell<Vec<Vec<i32>>> = const { RefCell::new(Vec::new()) };
}

/// TRTE: one step of ResearchToEpoch (0 unlock, 1 research all, 2 research self, 3 research kind 7, 4 show the
/// name); a negative step clears the collection.
pub fn ee_tech_capture_epoch_step(step: i32, epoch: i32) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut s = EPOCH_STEPS.lock().unwrap();
    if step < 0 {
        s.clear();
        return;
    }
    s.push(step as i32);
    s.push(epoch as i32);
}

/// TRTE's head (the epoch, the tree's epoch count, whether the player is the local one, the collected steps) into
/// `TRTE` header bytes, clearing the collected epoch steps.
pub fn research_to_epoch_bytes(epoch: i32, epochs: i32, local: bool) -> Vec<u8> {
    let mut s = EPOCH_STEPS.lock().unwrap();
    let mut r = Bytes::default();
    r.i32(epoch as i64).i32(epochs as i64).u32(local as u32).u32((s.len() / 2) as u32);
    for &v in s.iter() {
        r.i32(v as i64);
    }
    s.clear();
    r.0
}

/// EVUN: one unit an effect walks: its id, unit type, hit points, the flags (complex, built, on a tile, a part),
/// its flight time, whether the effect applies and the value written.
#[allow(clippy::too_many_arguments)]
pub fn ee_tech_capture_unit_step(
    id: u32,
    unit_type: i32,
    hit_points: i32,
    flags: u32,
    flight_time: i32,
    applies: bool,
    value: i32,
) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut s = UNIT_STEPS.lock().unwrap();
    for v in
        [id as i32, unit_type as i32, hit_points as i32, flags as i32, flight_time as i32, applies as i32, value as i32]
    {
        s.0.extend_from_slice(&v.to_le_bytes());
    }
    s.1 += 1;
}

/// EVUN's record of the walk whose units were collected (`inLoop`: 0 sight off, 1 sight on, 2 hit points, 3 pending
/// hit points, 4 flight time, 5 pending flight time, 6 area effects, 7 conversion).
pub fn ee_tech_capture_unit_walk(walk: i32, effect: i32, unit_type: i32, a: i32, b: i32) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut s = UNIT_STEPS.lock().unwrap();
    let mut r = Bytes::default();
    r.i32(walk as i64).i32(effect as i64).i32(unit_type as i64).i32(a as i64).i32(b as i64).u32(s.1);
    r.0.extend_from_slice(&s.0);
    capture::commit(tag(b"EVUN"), &r.0);
    s.0.clear();
    s.1 = 0;
}

/// TNWK: a tree walk begins (its steps nest per thread).
pub fn ee_tech_capture_walk_begin() {
    if capture::ee_app_capture_active() {
        WALKS.with(|w| w.borrow_mut().push(Vec::new()));
    }
}

/// TNWK: one step of the innermost walk (a node's id and what the walk did).
pub fn ee_tech_capture_walk_step(id: i32, action: i32) {
    if capture::ee_app_capture_active() {
        WALKS.with(|w| {
            if let Some(v) = w.borrow_mut().last_mut() {
                v.push(id as i32);
                v.push(action as i32);
            }
        });
    }
}

/// TNWK's (TNMT's, for the walks other threads ask: GetBuildTime, kind 6, and NeedsUnitMedia, 10) head: the kind,
/// the player index, two arguments, the result and the innermost walk's steps (taken off). The caller appends the
/// node's and tree's states and commits it under [`ee_tech_capture_walk_tag`].
pub fn capture_walk(kind: i32, player_index: i32, a: i32, b: i32, result: i32) -> Vec<u8> {
    let steps = WALKS.with(|w| w.borrow_mut().pop()).unwrap_or_default();
    let mut r = Bytes::default();
    r.i32(kind as i64)
        .i32(player_index as i64)
        .i32(a as i64)
        .i32(b as i64)
        .i32(result as i64)
        .u32((steps.len() / 2) as u32);
    for v in steps {
        r.i32(v as i64);
    }
    r.0
}

/// The tag of a walk's record: TNMT for the walks other threads ask too (kinds 6 and 10), else TNWK.
pub fn ee_tech_capture_walk_tag(kind: i32) -> u32 {
    if kind == 6 || kind == 10 {
        tag(b"TNMT")
    } else {
        tag(b"TNWK")
    }
}

// ---- CVMG: the civilization manager's and the powers' data and every query over it (was EECivCapture.cpp's
// CaptureManager; the premade civilizations' files, loaded through the C++, are the record's tail)

fn push_record<T: CivRecord>(r: &mut Bytes, v: &T) {
    v.write_le_bytes(&mut r.0);
}

/// A text as the C++'s Text: its strlen, then its bytes.
fn text(r: &mut Bytes, t: &[u8]) {
    let t = &t[..t.iter().position(|&b| b == 0).unwrap_or(t.len())];
    r.u32(t.len() as u32);
    r.0.extend_from_slice(t);
}

fn find_key(t: &civ::CivTables, rules: &ee_data::rules::Rules, key: &[u8]) -> (bool, EeTechCivUpgrade) {
    match t.find_upgrade_key(rules, key) {
        Some(u) => (true, u),
        None => (false, 0xdeadbeef),
    }
}

fn civ_manager_bytes() -> Bytes {
    civ::with_tables(|t| {
        let rules = civ::rules();
        let mut r = Bytes::default();
        let count = t.category_count();
        r.u32(count);
        for i in 0..=count {
            // one past: GetCategory's false
            let entry = t.category(i);
            r.u32(entry.is_some() as u32);
            if let Some(e) = entry {
                push_record(&mut r, e);
            }
            r.u32(entry.is_some() as u32).i32(entry.map_or(-7, |e| e.mNameID as i64));
            let levels = t.level_count(i);
            r.u32(levels);
            for k in 0..=levels + 1 {
                let (ok, v, b) = match t.category_level(i, k) {
                    Some(l) => (true, l.mValue, l.mBonus),
                    None => (false, -7.0f32, -7.0f32),
                };
                r.u32(ok as u32).f32(v).f32(b);
            }
            let id = t.ids.get(i as usize).map_or(&[][..], |v| v.as_slice());
            text(&mut r, id);
        }
        let civs: &[EeTechCivEntry] = &t.civilizations;
        r.u32(civs.len() as u32);
        for c in civs {
            push_record(&mut r, c);
        }
        r.u32(t.eras.len() as u32);
        for &era in &t.eras {
            r.i32(era as i64);
            let of_type: Vec<&EeTechCivEntry> = civs.iter().filter(|c| c.mEraNameID == era).collect();
            r.u32(of_type.len() as u32);
            for c in of_type {
                r.i32(c.mIndex as i64);
            }
        }
        // the upgrades: values, costs, keys both ways, legacy ids, counts
        let upgrades = t.upgrades();
        r.u32(upgrades.len() as u32);
        for &u in &upgrades {
            r.u32(u);
        }
        let mut some: Vec<EeTechCivUpgrade> = Vec::new();
        for &u in &upgrades {
            let (ok, v, b) = match t.category_level(u >> 16, u & 0xffff) {
                Some(l) => (true, l.mValue, l.mBonus),
                None => (false, -7.0f32, -7.0f32),
            };
            r.u32(ok as u32).f32(v).f32(b);
            r.i32(t.extra_cost(u) as i64);
            r.i32(some.iter().filter(|&&x| x >> 16 == u >> 16).count() as i64);
            some.push(u);
            let (keyed, key) = match t.upgrade_key(&rules, u) {
                Some(k) => (true, k),
                None => (false, Vec::new()),
            };
            r.u32(keyed as u32);
            text(&mut r, &key);
            let (ok, back) = find_key(t, &rules, &key);
            r.u32(ok as u32).u32(back);
            let (fits, legacy) = civ::to_legacy(u);
            r.u32(fits as u32).u32(legacy).u32(civ::from_legacy(legacy));
        }
        // keys that are not upgrades
        for key in [&b""[..], b".", b"nokey", b"special_powers.", b".attack", b"x.attack", b"special_powers.x"] {
            let (ok, back) = find_key(t, &rules, key);
            r.u32(ok as u32).u32(back);
        }
        // the levels: names, powers
        for level in 0..=0x50u32 {
            r.i32(civ::level_name_id(&rules, level) as i64);
            r.u32(civ::is_power_level(&rules, level) as u32);
            r.u32(civ::power_level(&rules, level));
            r.u32(t.power_upgrade(level));
            r.u32(((level & 7) << 16).wrapping_add(level & 0xffff));
        }
        // the powers
        r.u32(t.powers.len() as u32);
        for id in 0x20..=0x42 {
            let (ok, power) = match t.power(id) {
                Some(p) => (true, *p),
                None => (false, EeTechCivPower::default()),
            };
            r.u32(ok as u32);
            push_record(&mut r, &power);
        }
        r
    })
}

/// CVMG's head (the manager's and the powers' data and queries); the caller appends the premade civilizations'
/// files and commits it.
pub fn capture_civ_manager() -> Vec<u8> {
    civ_manager_bytes().0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(b: &[u8]) -> Vec<i32> {
        b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect()
    }

    #[test]
    fn a_node_s_state() {
        let n = EeTechNodeFields {
            mIsResearched: true,
            mIsAllowed: true,
            mPrerequisiteFlags: 6,
            mEpoch: 3,
            mObsoleteEpoch: 14,
            mResearchDelay: 2,
            ..Default::default()
        };
        let mut d = EeTechNodeDataFields {
            mID: 1004,
            mKind: 3,
            mMakesUnit: true,
            mResearchedWithEpoch: true,
            mPrerequisite1: 1001,
            mPrerequisite2: -1,
            mPrerequisite3: -1,
            mPrerequisite4: -1,
            ..Default::default()
        };
        let t = EeTechTreeFields {
            mCurrentEpoch: 4,
            mStartEpoch: 1,
            mEndEpoch: 14,
            mEpochsBeforeWonders: 1,
            ..Default::default()
        };
        let out = capture_node(&n, Some(&d), Some(&t), 15);
        assert_eq!(out.len() as u32, EE_TECH_CAPTURE_NODE_SIZE);
        assert_eq!(words(&out), [1004, 3, 14, 0x11, 2, 6, 4, 1, 14, 1, 15, 3, 9, 1001, -1, -1, -1]);
        // an epoch's prerequisite flags read 0; no record and no tree: -1s
        d.mID = 2;
        let r = node_bytes(&n, Some(&d), None, 15);
        assert_eq!(words(&r.0)[5..10], [0, -1, -1, -1, -1]);
        let r = node_bytes(&n, None, None, 15);
        assert_eq!(words(&r.0)[0], -1);
        assert_eq!(words(&r.0)[11..], [-1, 0, -1, -1, -1, -1]);
        let tr = capture_tree(&t, 2);
        assert_eq!(tr.len() as u32, EE_TECH_CAPTURE_TREE_SIZE);
        assert_eq!(words(&tr), [2, 4, 1, 14, 1]);
    }

    #[test]
    fn the_collections() {
        // no capture in a test: the steps are not collected
        ee_tech_capture_epoch_step(1, 3);
        assert_eq!(research_to_epoch_bytes(5, 15, true).len(), 16);
        EPOCH_STEPS.lock().unwrap().extend([1, 3, 4, 3]);
        let out = research_to_epoch_bytes(5, 15, true);
        assert_eq!(out.len(), 32);
        assert_eq!(words(&out), [5, 15, 1, 2, 1, 3, 4, 3]);
        assert!(EPOCH_STEPS.lock().unwrap().is_empty());
        WALKS.with(|w| w.borrow_mut().push(vec![1004, 2]));
        let b = capture_walk(3, 1, 7, 8, 9);
        assert_eq!(words(&b), [3, 1, 7, 8, 9, 1, 1004, 2]);
        assert_eq!(ee_tech_capture_walk_tag(6), tag(b"TNMT"));
        assert_eq!(ee_tech_capture_walk_tag(3), tag(b"TNWK"));
    }

    #[test]
    fn the_civ_manager_head() {
        // the head starts with the category count, and each category's known flag; it always ends with the 0x23
        // powers' records (a flag and 152 bytes each). Independent of the test order: under civ_tests.rs's lock (every
        // test that loads tables takes it) with the tables it resets to the empty ones, which the head is then made of
        // (a branch without this lock saw a premade civilization another test loaded between the two heads: 132
        // bytes, its record and its era's)
        let _g = crate::tech::civ_tests::locked();
        let empty = || {
            civ::ee_tech_civ_category_count() == 0
                && civ::ee_tech_civ_civilization_count() == 0
                && civ::ee_tech_civ_era_count() == 0
        };
        assert!(empty());
        let r = civ_manager_bytes();
        assert_eq!(words(&r.0[..4])[0] as u32, civ::ee_tech_civ_category_count());
        assert!(r.0.len() >= 4 + 0x51 * 20 + 4 + 0x23 * (4 + std::mem::size_of::<EeTechCivPower>()));
        assert_eq!(std::mem::size_of::<EeTechCivPower>(), 152);
        assert_eq!(std::mem::size_of::<EeTechCivEntry>(), 120);
        let mut b = Bytes::default();
        text(&mut b, b"ab\0cd");
        assert_eq!(b.0, [2, 0, 0, 0, b'a', b'b']);
        assert_eq!(civ::with_tables(|t| find_key(t, &civ::rules(), b"nokey")), (false, 0xdeadbeef));
        let p = capture_civ_manager();
        assert!(empty());
        assert_eq!(p, r.0);
    }
}
