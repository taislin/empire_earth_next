//! TEST ONLY: the tech tree's plain records of the simulation capture (ee/EETechCapture.h; was EETechCapture.cpp's
//! `EETechCaptureNode`, `Epoch`, `Tree`, `Cost`, `Rescale`, `EECalamityCapture` and the TRTE, EVUN and TNWK
//! collections): the node's, epoch's and tree's state from their Rust records, the records made of their arguments,
//! and the steps a ResearchToEpoch, an effect's unit walk and a tree walk collect before their record.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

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

/// CVAF and CVAP start with the same player fields. The last CVAF flag
/// also comes from this snapshot, before any host calls.
pub fn civilization_fields(player: Option<&crate::world::Player>) -> (Vec<u8>, bool) {
    let mut r = Bytes::default();
    let Some(p) = player else {
        r.i32(-1);
        return (r.0, false);
    };
    r.i32(p.rts.mPlayerID as i64)
        .i32(p.fields.mPopulationLimitBonus as i64)
        .f32(p.fields.mTributeFee)
        .u32(p.fields.mBB44 as u32)
        .f32(p.fields.mConversionFactor)
        .f32(p.saved.mHighGroundBonus)
        .i32(p.fields.mShareBonus as i64)
        .i32(p.fields.mMiningLimit as i64);
    (r.0, p.saved.mCivUpgradesPurchased)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpgradePhase {
    Before,
    After,
    AfterPower,
}

pub struct UpgradeSnapshot {
    record: Bytes,
    power: Option<PowerSnapshot>,
}

struct PowerSnapshot {
    media_count: u32,
    purchased: Vec<u32>,
    tree: Vec<u8>,
}

impl UpgradeSnapshot {
    /// The rules are accessed after releasing the world borrow.
    pub fn bytes(mut self) -> Vec<u8> {
        if let Some(power) = self.power {
            self.record.u32(power.media_count);
            let rules = civ::rules();
            // Flaming Arrows through the two IDs after Just In Time Manufacturing.
            for id in 0x26..=0x3c + 2 {
                self.record.u32(civ::has_power(&rules, &power.purchased, id) as u32);
            }
            self.record.0.extend(power.tree);
        }
        self.record.0
    }
}

/// CVAP. The first half includes the class count and IDs. The second
/// reuses those exact IDs even if the upgrade changed their slots.
pub fn civilization_upgrades(
    world: &crate::World,
    player: usize,
    types: &[u32],
    phase: UpgradePhase,
) -> UpgradeSnapshot {
    let p = world.player_by_handle(player as u64);
    let mut r = Bytes(civilization_fields(p).0);
    if phase == UpgradePhase::Before {
        r.u32(types.len() as u32);
    }
    for &kind in types {
        if phase == UpgradePhase::Before {
            r.u32(kind);
        }
        let upgrade = u16::try_from(kind)
            .ok()
            .and_then(|class| world.unit_classes().get(crate::ids::ClassId::new(class)))
            .and_then(|_| p?.objects.upgrades.get(kind as usize))
            .and_then(|&handle| world.upgrade(handle));
        if let Some(upgrade) = upgrade {
            r.0.extend(crate::scenario::event::upgrade_bytes(&upgrade.fields));
        } else {
            r.u32(0);
        }
    }
    let power = p.filter(|_| phase == UpgradePhase::AfterPower).map(|p| {
        let lists = p.lists.as_deref().expect("live player for mLists");
        PowerSnapshot {
            media_count: lists[crate::units::player_lists::PlayerList::Media].len() as u32,
            purchased: p.civilization.mPurchasedUpgrades.as_slice().to_vec(),
            tree: civilization_tree(world, player),
        }
    });
    UpgradeSnapshot { record: r, power }
}

/// CVAP preserves both the per-epoch keys and missing catalogue entries.
fn civilization_tree(world: &crate::World, player: usize) -> Vec<u8> {
    let Some(tree) =
        world.player_id_of_addr(player).and_then(|id| world.player(id)).and_then(|p| p.objects.mTechnologies)
    else {
        return Vec::new();
    };
    let s = world.tech();
    let fields = s.tree_fields(tree);
    let mut r = tree_bytes(fields, fields.mPlayerIndex);
    let ids = s.node_keys(tree, None);
    let count = r.0.len();
    r.u32(0);
    for id in ids {
        let flags = s.tree_get(tree, id).map_or(0, |node| {
            let f = s.fields(node);
            f.mIsResearched as u32
                | (f.mIsObsolete as u32) << 1
                | (f.mIsAvailable as u32) << 2
                | (f.mIsAllowed as u32) << 3
                | 16
        });
        r.i32(id.into()).u32(flags);
    }
    let n = ((r.0.len() - count - 4) / 8) as u32;
    r.0[count..count + 4].copy_from_slice(&n.to_le_bytes());
    r.0
}

/// EVHP: one unit's hit points (0) or flight time (1) rescaled by an effect.
#[cfg(not(test))]
pub(crate) fn ee_tech_capture_rescale(
    owner: &capture::Recording,
    what: i32,
    unit: u32,
    value: i32,
    old_maximum: u32,
    new_maximum: i32,
    amount: f32,
) {
    let mut r = Bytes::default();
    r.i32(what as i64).u32(unit as u32).i32(value as i64).u32(old_maximum as u32).i32(new_maximum as i64).f32(amount);
    owner.commit(tag(b"EVHP"), &r.0);
}

/// CALC: class, caster, target, location, player and creation status.
pub(super) fn calamity(owner: &capture::Recording, order: super::calamity_record::CastOrder, created: bool) {
    use super::calamity_record::CastTarget;
    let (kind, id, x, y) = match order.target {
        CastTarget::Global => (0, 0, 0, 0),
        CastTarget::Location(x, y) => (1, 0, x, y),
        CastTarget::Unit(id) => (2, id, 0, 0),
    };
    let mut r = Bytes::default();
    r.i32(kind).u32(order.class).u32(order.caster).u32(id);
    r.i32(x.into()).i32(y.into()).u32(order.player).u32(u32::from(created));
    owner.commit(tag(b"CALC"), &r.0);
}

/// Nested TNWK walks belong to the current tech host. A nested host has its
/// own stack, including when a callback starts a separate tree operation.
#[derive(Default)]
pub(super) struct Walks(Vec<Vec<[i32; 2]>>);

impl Walks {
    pub(super) fn begin(&mut self) {
        self.0.push(Vec::new());
    }

    pub(super) fn step(&mut self, id: i32, action: i32) {
        if let Some(steps) = self.0.last_mut() {
            steps.push([id, action]);
        }
    }

    pub(super) fn finish(&mut self) -> Vec<[i32; 2]> {
        self.0.pop().unwrap_or_default()
    }
}

/// TRTE's head and the steps executed by this ResearchToEpoch.
pub(super) fn research_to_epoch_bytes(epoch: i32, epochs: i32, local: bool, steps: &[[i32; 2]]) -> Vec<u8> {
    let mut r = Bytes::default();
    r.i32(epoch as i64).i32(epochs as i64).u32(local as u32).u32(steps.len() as u32);
    for &[step, id] in steps {
        r.i32(step as i64).i32(id as i64);
    }
    r.0
}

/// EVUN records belong to the event host executing the unit walk.
#[derive(Default)]
pub(crate) struct UnitSteps(Vec<[i32; 7]>);

impl UnitSteps {
    #[cfg(not(test))]
    pub(crate) fn push(&mut self, step: [i32; 7]) {
        self.0.push(step);
    }

    fn bytes(&mut self, header: [i32; 5]) -> Vec<u8> {
        let mut r = Bytes::default();
        for field in header {
            r.i32(field as i64);
        }
        r.u32(self.0.len() as u32);
        for field in self.0.drain(..).flatten() {
            r.i32(field as i64);
        }
        r.0
    }

    #[cfg(not(test))]
    pub(crate) fn commit(&mut self, owner: &capture::Recording, header: [i32; 5]) {
        if owner.active() {
            owner.commit(tag(b"EVUN"), &self.bytes(header));
        }
    }
}

/// TNWK and TNMT share a header. Media queries have no steps.
pub(super) fn capture_walk(kind: i32, player_index: i32, a: i32, b: i32, result: i32, steps: &[[i32; 2]]) -> Vec<u8> {
    let mut r = Bytes::default();
    r.i32(kind as i64).i32(player_index as i64).i32(a as i64).i32(b as i64).i32(result as i64).u32(steps.len() as u32);
    for &[id, action] in steps {
        r.i32(id as i64).i32(action as i64);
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

fn civ_manager_bytes(t: &civ::CivTables) -> (Bytes, Vec<EeTechCivEntry>) {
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
    (r, civs.to_vec())
}

/// The recording and the immutable civilization catalogue used by one application.
/// Neither the stream nor the world stays borrowed over file or upgrade callbacks.
#[derive(Clone)]
pub struct CivilizationFiles {
    owner: std::sync::Arc<capture::Recording>,
    tables: std::sync::Arc<civ::CivTables>,
}

impl CivilizationFiles {
    pub fn from_world(world: &crate::World) -> Self {
        Self { owner: world.shared.recording.clone(), tables: world.tech().civ.clone() }
    }

    /// CVMG's head, once per recording. The caller appends the premade files.
    pub fn manager(&self) -> Option<(Vec<u8>, Vec<EeTechCivEntry>)> {
        if !self.owner.claim_civ_manager() {
            return None;
        }
        let (head, entries) = civ_manager_bytes(&self.tables);
        Some((head.0, entries))
    }

    pub fn tables(&self) -> &civ::CivTables {
        &self.tables
    }
    pub fn recording(&self) -> &capture::Recording {
        &self.owner
    }

    pub fn commit(&self, name: &[u8; 4], payload: &[u8]) {
        self.owner.commit(tag(name), payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(b: &[u8]) -> Vec<i32> {
        b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect()
    }

    #[test]
    fn civilization_files_hold_the_original_tables_and_stream_across_reload() {
        let mut world = crate::World::new();
        let files = CivilizationFiles::from_world(&world);
        let owner = world.shared.recording.clone();
        world.tech_mut().civ_mut().eras.push(44);
        assert!(files.tables().eras.is_empty());
        let changed = CivilizationFiles::from_world(&world);
        assert_eq!(changed.tables().eras, [44]);
        drop(world);
        assert!(std::ptr::eq(files.recording(), owner.as_ref()));
        assert!(std::ptr::eq(changed.recording(), files.recording()));
    }

    #[test]
    fn civilization_upgrade_halves_keep_missing_classes_and_player_fields() {
        let mut world = crate::World::new();
        let mut p = crate::world::Player::new();
        p.rts.mPlayerID = 4;
        p.saved.mCivUpgradesPurchased = true;
        p.fields.mMiningLimit = 9;
        assert!(civilization_fields(Some(&p)).1);
        let player = world.register_unplaced_player(Box::new(p)) as usize;
        let before = words(&civilization_upgrades(&world, player, &[1, u32::MAX], UpgradePhase::Before).bytes());
        assert_eq!(before[0], 4);
        assert_eq!(&before[7..], &[9, 2, 1, 0, -1, 0]);
        let after = words(&civilization_upgrades(&world, player, &[1, u32::MAX], UpgradePhase::After).bytes());
        assert_eq!(&after[7..], &[9, 0, 0]);
        assert_eq!(words(&civilization_upgrades(&world, 0, &[1], UpgradePhase::After).bytes()), [-1, 0]);
    }

    #[test]
    fn civilization_uses_the_players_tree_keys_and_catalogue() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        world.set_player(slot, Box::new(crate::world::Player::new()));
        let player = world.player_handle(slot) as usize;
        assert!(civilization_tree(&world, player).is_empty());
        let s = world.tech_mut();
        let tree = s.new_tree();
        let epoch = s.prepare_epoch(tree, 0);
        let node = s.prepare_node(epoch);
        s.node_data_mut(node).unwrap().fields.mID = 1000;
        let f = s.fields_mut(node);
        f.mIsResearched = true;
        f.mIsObsolete = false;
        f.mIsAvailable = true;
        f.mIsAllowed = false;
        s.index_database_node(epoch, 0, node);
        s.lists_mut(epoch).unwrap().nodes.insert(2000, node);
        assert_eq!(s.node_keys(tree, Some(-1)).count(), 0);
        assert_eq!(s.node_keys(tree, Some(0)).collect::<Vec<_>>(), [1000, 2000]);
        world.player_mut(slot).unwrap().objects.mTechnologies = Some(tree);
        let bytes = civilization_tree(&world, player);
        assert_eq!(&words(&bytes)[5..], &[2, 1000, 21, 2000, 0]);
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
        assert_eq!(research_to_epoch_bytes(5, 15, true, &[]).len(), 16);
        let out = research_to_epoch_bytes(5, 15, true, &[[1, 3], [4, 3]]);
        assert_eq!(words(&out), [5, 15, 1, 2, 1, 3, 4, 3]);
        let mut walks = Walks::default();
        walks.begin();
        walks.step(1004, 2);
        walks.begin();
        walks.step(17, 1);
        assert_eq!(walks.finish(), [[17, 1]]);
        let b = capture_walk(3, 1, 7, 8, 9, &walks.finish());
        assert_eq!(words(&b), [3, 1, 7, 8, 9, 1, 1004, 2]);
        assert_eq!(ee_tech_capture_walk_tag(6), tag(b"TNMT"));
        assert_eq!(ee_tech_capture_walk_tag(3), tag(b"TNWK"));
    }

    #[test]
    fn simultaneous_event_hosts_drain_only_their_own_units() {
        let mut outer = UnitSteps(vec![[1, 2, 3, 4, 5, 1, 7]]);
        let mut nested = UnitSteps(vec![[8, 9, 10, 11, 12, 0, 13]]);
        let header = [2, 3, 4, 5, 6];
        assert_eq!(words(&nested.bytes(header)), [2, 3, 4, 5, 6, 1, 8, 9, 10, 11, 12, 0, 13]);
        assert_eq!(words(&outer.bytes(header)), [2, 3, 4, 5, 6, 1, 1, 2, 3, 4, 5, 1, 7]);
        assert_eq!(words(&outer.bytes(header)), [2, 3, 4, 5, 6, 0]);
    }

    #[test]
    fn the_civ_manager_head() {
        // the head starts with the category count, and each category's known flag; it always ends with the 0x23
        // powers' records (a flag and 152 bytes each). Both heads use the same empty test tables.
        let _fixture = crate::tech::civ_tests::CivFixture::empty();
        let empty = || {
            civ::ee_tech_civ_category_count() == 0
                && civ::premade_civilizations().is_empty()
                && civ::ee_tech_civ_era_count() == 0
        };
        assert!(empty());
        let (r, entries) = civ_manager_bytes(&civ::catalog());
        assert!(entries.is_empty());
        assert_eq!(words(&r.0[..4])[0] as u32, civ::ee_tech_civ_category_count());
        assert!(r.0.len() >= 4 + 0x51 * 20 + 4 + 0x23 * (4 + std::mem::size_of::<EeTechCivPower>()));
        assert_eq!(std::mem::size_of::<EeTechCivPower>(), 152);
        assert_eq!(std::mem::size_of::<EeTechCivEntry>(), 120);
        let mut b = Bytes::default();
        text(&mut b, b"ab\0cd");
        assert_eq!(b.0, [2, 0, 0, 0, b'a', b'b']);
        assert_eq!(find_key(&civ::catalog(), &civ::rules(), b"nokey"), (false, 0xdeadbeef));
        let (Bytes(p), premade) = civ_manager_bytes(&civ::catalog());
        assert!(premade.is_empty());
        assert!(empty());
        assert_eq!(p, r.0);
    }
}
