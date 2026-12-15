use super::*;
use std::collections::{BTreeMap, VecDeque};

/// A node's two records copied out of the world's tech store; changes are written back when it drops.
struct RecMut {
    id: TechNodeId,
    f: EeTechNodeFields,
    d: EeTechNodeDataFields,
    was: (EeTechNodeFields, EeTechNodeDataFields),
}

impl Drop for RecMut {
    fn drop(&mut self) {
        if (self.f, self.d) != self.was {
            let (f, d) = (self.f, self.d);
            store::with_mut(|s| {
                *s.fields_mut(self.id) = f;
                s.node_data_mut(self.id).unwrap().fields = d;
            });
        }
    }
}

/// A node (or an epoch) in the world's tech store with its data.
fn make(id: i32, prerequisites: [i32; 4], epoch: bool) -> TechNodeId {
    let mut f = node_fields_new();
    let d = EeTechNodeDataFields {
        mID: id,
        mPrerequisite1: prerequisites[0],
        mPrerequisite2: prerequisites[1],
        mPrerequisite3: prerequisites[2],
        mPrerequisite4: prerequisites[3],
        ..Default::default()
    };
    f.mPrerequisiteFlags = tree::initial_prerequisite_flags(&prerequisites);
    store::test_node(f, Some(d), epoch)
}

/// The C++ side: the tree's containers, the captured entry points back into the bodies, a log of the rest.
pub(in crate::tech) struct World {
    tree: TechTreeId,
    epochs: Vec<TechNodeId>,
    nodes: Vec<BTreeMap<i32, TechNodeId>>,
    pub(in crate::tech) log: Vec<String>,
    file: VecDeque<i32>,
    fail_read: Option<usize>,
    unresearch_after_count: Option<i32>,
    reads: usize,
    effects: BTreeMap<i32, Vec<[i32; 3]>>,
    local: bool,
    pub(in crate::tech) media_effects: Vec<crate::scenario::event::EeScenarioEvEffect>,
    pub(in crate::tech) media_log: Vec<(Media, i32, bool)>,
}

impl World {
    /// Epochs 0..3 with required counts; nodes by epoch: (id, prerequisites).
    pub(in crate::tech) fn new(nodes: &[(i32, i32, [i32; 4])]) -> World {
        let tree = store::new_tree();
        store::with_tree_mut(tree, |tf| {
            tf.mEndEpoch = 2;
            tf.mEpochsBeforeWonders = 1;
        });
        let mut w = World {
            tree,
            epochs: Vec::new(),
            nodes: (0..3).map(|_| BTreeMap::new()).collect(),
            log: Vec::new(),
            file: VecDeque::new(),
            fail_read: None,
            unresearch_after_count: None,
            reads: 0,
            effects: BTreeMap::new(),
            local: false,
            media_effects: Vec::new(),
            media_log: Vec::new(),
        };
        for e in 0..3 {
            let p = make(e, [0; 4], true);
            store::with_mut(|s| {
                s.fields_mut(p).mEpoch = e;
                s.fields_mut(p).mRequiredSOL = 1;
                s.node_data_mut(p).unwrap().fields.mResearchedEvent = 100 + e;
            });
            w.epochs.push(p);
        }
        for &(epoch, id, prerequisites) in nodes {
            let p = make(id, prerequisites, false);
            let e = w.epochs[epoch as usize];
            store::with_mut(|s| {
                s.fields_mut(p).mEpoch = epoch;
                let d = &mut s.node_data_mut(p).unwrap().fields;
                d.mResearchedEvent = id + 5;
                d.mObsoleteEvent = id + 6;
                s.lists_mut(e).unwrap().nodes.insert(id, p);
            });
            w.nodes[epoch as usize].insert(id, p);
        }
        w
    }
    fn publish(&self) {
        // Publish the same epoch and node IDs used by this fixture's walk host.
        for (epoch, nodes) in self.nodes.iter().enumerate() {
            for &id in nodes.keys() {
                store::with_mut(|s| s.register_node_epoch(id, epoch as i32));
            }
        }
        store::with_tree_mut(self.tree, |t| t.epochs_mut().clone_from(&self.epochs));
    }
    fn checksum(&self) -> TreeChecksum {
        self.publish();
        store::with(|s, _| s.tree_checksum(self.tree))
    }
    fn t(&self) -> Tree {
        Tree(self.tree)
    }
    fn find(&self, id: i32) -> TechNodeId {
        if id < 3 {
            self.epochs[id as usize]
        } else {
            *self.nodes.iter().find_map(|m| m.get(&id)).unwrap()
        }
    }
    fn rec(&mut self, id: i32) -> RecMut {
        let n = self.find(id);
        let (f, d) = (self.node_fields(n), self.node_data(n));
        RecMut { id: n, f, d, was: (f, d) }
    }
    fn with_tree<R>(&self, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
        store::with_tree(self.tree, f)
    }
    fn with_tree_mut<R>(&mut self, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
        store::with_tree_mut(self.tree, f)
    }
    fn saved_copy(&self) -> EeTechTreeSaved {
        self.with_tree(|t| t.mSaved.as_deref().cloned().unwrap_or_default())
    }
    fn epoch_index(&self, n: TechNodeId) -> Option<usize> {
        self.epochs.iter().position(|&e| e == n)
    }
    fn logged(&self, prefix: &str) -> Vec<String> {
        self.log.iter().filter(|l| l.starts_with(prefix)).cloned().collect()
    }
}

impl TreeRecords for World {
    fn tree(&self) -> Tree {
        self.t()
    }
    fn verify_failed(&mut self, line: i32) {
        self.log.push(format!("verify {line}"))
    }
    fn read_store<R>(&self, f: impl FnOnce(&store::TechStore, &crate::World) -> R) -> R {
        store::with(f)
    }
    fn write_store<R>(&mut self, f: impl FnOnce(&mut store::TechStore) -> R) -> R {
        store::with_mut(f)
    }

    fn epochs(&mut self) -> i32 {
        self.epochs.len() as i32
    }
    fn epoch_count(&mut self) -> i32 {
        3
    }
    fn epoch(&mut self, index: i32) -> TechNodeId {
        self.epochs[index as usize]
    }
    fn node(&mut self, id: i32) -> Option<TechNodeId> {
        if (0..3).contains(&id) {
            Some(self.epochs[id as usize])
        } else {
            self.nodes.iter().find_map(|m| m.get(&id).copied())
        }
    }
    fn epoch_of(&mut self, id: i32) -> i32 {
        if (0..3).contains(&id) {
            id
        } else {
            self.nodes.iter().position(|m| m.contains_key(&id)).map_or(-1, |e| e as i32)
        }
    }
}
impl TechHost for World {
    fn active_recording(&self) -> Option<std::sync::Arc<crate::app::capture::Recording>> {
        None
    }
    fn player_index(&mut self) -> i32 {
        self.log.push("player index".into());
        2
    }
    fn research_node(&mut self, n: TechNodeId, unit: Option<crate::ids::UnitId>) -> i32 {
        let id = self.node_id(n);
        self.log.push(format!("research {id}"));
        if self.epoch_index(n).is_some() {
            epoch_research(self, self.t(), n, id, unit)
        } else {
            node_research(self, n, unit)
        }
    }
    fn research_epoch(&mut self, e: TechNodeId, id: i32, unit: Option<crate::ids::UnitId>) -> i32 {
        epoch_research(self, self.t(), e, id, unit)
    }
    fn set_prerequisite(&mut self, n: TechNodeId, id: i32) {
        node_set_prerequisite(self, n, id)
    }
    fn add_sol(&mut self, e: TechNodeId) {
        epoch_add_sol(self, self.t(), e)
    }
    fn update_availability(&mut self, e: TechNodeId) {
        epoch_update_availability(self, self.t(), e)
    }
    fn walk_begin(&mut self) {
        self.log.push("begin".into())
    }
    fn walk_step(&mut self, id: i32, action: i32) {
        self.log.push(format!("step {id} {action}"))
    }
    fn walk(&mut self, kind: i32, with_tree: bool, node: Option<TechNodeId>, a: i32, b: i32, result: i32) {
        let node_id = node.map_or(-1, |n| self.node_id(n));
        self.log.push(format!("walk {kind} {a} {b} {result} {} {node_id}", i32::from(with_tree)))
    }
    fn capture_epochs(&mut self, change: EpochChange) {
        self.log.push(format!("epochs {change:?}"))
    }
    fn with_epoch_steps(&mut self, run: impl FnOnce(&mut Self, i32)) {
        self.log.push("events false".into());
        self.log.push("begin epochs".into());
        let slots = self.epochs();
        run(self, slots);
        self.log.push("events true".into());
    }
    fn epoch_step(&mut self, step: i32, epoch: i32) {
        self.log.push(format!("epoch step {step} {epoch}"))
    }
    fn capture_research(&mut self, epoch: i32, local: bool) {
        self.log.push(format!("capture research {epoch} {local}"))
    }
    fn effect_count(&mut self, n: TechNodeId) -> i32 {
        if !self.media_effects.is_empty() {
            return self.media_effects.len() as i32;
        }
        let id = self.node_id(n);
        self.effects.get(&id).map_or(0, |v| v.len() as i32)
    }
    fn effect(&mut self, n: TechNodeId, index: i32) -> crate::scenario::event::EeScenarioEvEffect {
        if !self.media_effects.is_empty() {
            return self.media_effects[index as usize];
        }
        let id = self.node_id(n);
        let [mKind, mUnitClass, mTechnology] = self.effects[&id][index as usize];
        crate::scenario::event::EeScenarioEvEffect { mKind, mUnitClass, mTechnology, ..Default::default() }
    }
    fn trigger(&mut self, event: i32, id: i32, _unit: Option<crate::ids::UnitId>) {
        self.log.push(format!("trigger {event} {id}"))
    }
    fn update_interface(&mut self, changed: bool) {
        self.log.push(format!("ui {}", i32::from(changed)))
    }
    fn on_researched(&mut self, id: i32) {
        self.log.push(format!("researched {id}"))
    }
    fn count_research(&mut self) {
        self.log.push("research count".into())
    }
    fn count_epoch(&mut self) {
        self.log.push("epoch count".into())
    }
    fn set_epoch_stat(&mut self, epoch: i32) {
        self.log.push(format!("epoch stat {epoch}"))
    }
    fn unload_unit_media(&mut self, class: i32) {
        self.log.push(format!("unload {class}"))
    }
    fn is_local(&mut self) -> bool {
        self.local
    }
    fn show_epoch_name(&mut self, id: i32) {
        self.log.push(format!("show epoch {id}"))
    }
    fn needs_unit_media(&mut self, node: TechNodeId) -> bool {
        self.node_data(node).mUnitClass == 77
    }
    fn media(&mut self, _: &crate::tech::area_records::AreaRecords, _player: usize, kind: Media, id: i32, load: bool) {
        self.media_log.push((kind, id, load));
    }
}
impl TechFile for World {
    fn read_long(&mut self, value: &mut i32) -> i32 {
        self.reads += 1;
        if self.fail_read == Some(self.reads) {
            return 1;
        }
        let Some(x) = self.file.pop_front() else { return 1 };
        *value = x;
        0
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        let mut v = i32::from(*value);
        let r = self.read_long(&mut v);
        *value = v != 0;
        r
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.file.push_back(value);
        if let (3, Some(id)) = (self.file.len(), self.unresearch_after_count) {
            self.unresearch_after_count = None;
            self.rec(id).f.mIsResearched = false;
        }
        0
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.write_long(i32::from(value))
    }
}
/// The game's epoch 1 tree: 1000 (comes with epoch 0), 1001 (needs 1000; counts toward the next epoch), 2000 in
/// epoch 1.
fn game() -> World {
    let mut w = World::new(&[(0, 1000, [0; 4]), (0, 1001, [1000, 0, 0, 0]), (1, 2000, [0; 4])]);
    w.rec(1000).d.mAvailableWithEpoch = true;
    w.rec(1001).d.mCountsTowardEpoch = true;
    w
}

#[test]
fn the_start_unlocks_and_researches_the_first_epoch() {
    let mut w = game();
    let t = w.t();
    tree_set_epoch_range(&mut w, t, 0, 2);
    // the captures and the steps in the original's order
    assert_eq!(w.log[0], "epochs Range { start: 0, end: 2 }");
    assert_eq!(w.log[1], "epochs ResearchTo(0)");
    assert_eq!(w.log[2], "events false");
    assert!(w.log.last().unwrap() == "events true");
    let e0 = w.rec(0);
    assert!(e0.f.mIsAvailable && e0.f.mIsResearched && e0.f.mCurrentSOL == 1);
    assert!(w.rec(1000).f.mIsAvailable);
    assert_eq!(w.rec(1000).f.mPrerequisiteFlags, tree::PREREQUISITE_ALL);
    // 1001 has the epoch, waits for 1000
    assert!(!w.rec(1001).f.mIsAvailable);
    assert_eq!(w.rec(1001).f.mPrerequisiteFlags, 0x1d);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 0);
    assert!(w.log.contains(&"trigger 100 0".to_string()));
    assert!(w.log.contains(&"researched 0".to_string()));
    // the unlock's walk: its steps (1000 made available, 1001 given the epoch), then the record
    let unlock = w.log.iter().position(|l| l.starts_with("walk 0 ")).unwrap();
    assert_eq!(w.log[unlock], "walk 0 0 0 0 1 0");
    assert_eq!(&w.logged("step 100")[..2], &["step 1000 1", "step 1001 2"]);
}

#[test]
fn research_counts_toward_the_next_epoch() {
    let mut w = game();
    let t = w.t();
    tree_set_epoch_range(&mut w, t, 0, 2);
    w.rec(1).f.mIsCountingSOL = true;
    w.log.clear();
    tree_research(&mut w, t, 1000, None);
    assert!(w.rec(1000).f.mIsResearched);
    assert_eq!(w.log, vec!["research 1000", "trigger 1005 1000", "ui 0", "researched 1000"]);
    // not available yet: refused, nothing counted
    w.log.clear();
    tree_research(&mut w, t, 1001, None);
    assert_eq!(w.log, vec!["research 1001"]);
    tree_set_prerequisite(&mut w, 1001, 1000);
    assert!(w.rec(1001).f.mIsAvailable);
    assert!(w.log.contains(&format!("trigger {} 1001", EVENT_HOOK_TECH_RESEARCHED)));
    assert!(w.log.contains(&"research count".to_string()));
    w.log.clear();
    tree_research(&mut w, t, 1001, None);
    assert_eq!(w.rec(1).f.mCurrentSOL, 1);
    assert!(w.rec(1).f.mIsAvailable);
    assert!(w.log.contains(&format!("trigger {} 1", EVENT_HOOK_EPOCH_AVAILABLE)));
    // the epoch's research: the statistics series, the tree's epoch
    w.log.clear();
    tree_research(&mut w, t, 1, None);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 1);
    assert!(w.log.contains(&"epoch count".to_string()));
    assert_eq!(w.rec(2000).f.mPrerequisiteFlags, 0x1f);
    // a refused id outside every epoch: nothing at all
    w.log.clear();
    tree_research(&mut w, t, 9999, None);
    assert!(w.log.is_empty());
}

#[test]
fn availability_and_obsolescence_by_kind() {
    let mut w = game();
    let t = w.t();
    let n = w.epochs[0];
    w.rec(0).f.mIsAvailable = true;
    assert!(store::with(|s, _| available_in(s, t, n, s.epochs.count)));
    w.rec(0).f.mObsoleteEpoch = -5;
    // an epoch's obsolescence is its flag alone
    assert!(!store::with(|s, _| obsolete_in(s, t, n, s.epochs.count)));
    let n = w.nodes[0][&1000];
    w.rec(1000).f.mObsoleteEpoch = -1;
    assert!(store::with(|s, _| obsolete_in(s, t, n, s.epochs.count)));
    w.rec(1000).f.mIsAvailable = true;
    assert!(!store::with(|s, _| available_in(s, t, n, s.epochs.count)));
}

#[test]
fn obsolete_nodes_unload_their_media_unless_kept() {
    let mut w = game();
    let t = w.t();
    w.rec(1001).d.mUnitClass = 77;
    w.rec(1001).f.mIsUnitMediaLoaded = true;
    tree_make_obsolete(&mut w, t, 1001);
    assert!(w.rec(1001).f.mIsObsolete && !w.rec(1001).f.mIsUnitMediaLoaded);
    assert!(w.log.contains(&"unload 77".to_string()));
    assert!(w.log.contains(&"walk 5 1 0 3 1 1001".to_string()));
    assert_eq!(w.log.last().unwrap(), "walk 4 1001 0 1 1 0");
    // again: already obsolete, nothing fires
    w.log.clear();
    let n = w.nodes[0][&1001];
    node_set_obsolete(&mut w, n, true, false);
    assert_eq!(w.log, vec!["begin", "walk 5 1 0 0 1 1001"]);
    // kept media
    w.rec(1000).d.mUnitClass = 77;
    w.rec(1000).f.mIsUnitMediaLoaded = true;
    let n = w.nodes[0][&1000];
    node_set_obsolete(&mut w, n, true, true);
    assert!(w.rec(1000).f.mIsUnitMediaLoaded);
    // the epoch itself while ahead: its obsolete event; once reached: nothing
    w.log.clear();
    tree_make_obsolete(&mut w, t, 2);
    assert!(w.rec(2).f.mIsObsolete);
    assert_eq!(w.log[1], "trigger 0 2");
    w.with_tree_mut(|t| t.mCurrentEpoch = 1);
    w.log.clear();
    tree_make_obsolete(&mut w, t, 1);
    assert_eq!(w.log, vec!["begin", "walk 4 1 0 3 1 1"]);
    // outdated nodes of the epochs up to the current one
    w.rec(2000).f.mObsoleteEpoch = 0;
    tree_obsolete_outdated(&mut w, t);
    assert!(w.rec(2000).f.mIsObsolete);
}

#[test]
fn the_editor_flag_recurses_both_ways() {
    let mut w =
        World::new(&[(0, 1000, [0; 4]), (0, 1001, [1000, 0, 0, 0]), (0, 1002, [0, 0, 0, 1001]), (1, 2000, [0; 4])]);
    let a = w.nodes[0][&1000];
    node_set_editor_obsoleted(&mut w, a, true, true);
    assert!(
        w.rec(1000).f.mScenEditorObsoleted && w.rec(1001).f.mScenEditorObsoleted && w.rec(1002).f.mScenEditorObsoleted
    );
    assert!(!w.rec(2000).f.mScenEditorObsoleted);
    let c = w.nodes[0][&1002];
    node_set_editor_obsoleted(&mut w, c, false, true);
    assert!(!w.rec(1000).f.mScenEditorObsoleted && !w.rec(1001).f.mScenEditorObsoleted);
    // without recursion only the node
    node_set_editor_obsoleted(&mut w, a, true, false);
    assert!(w.rec(1000).f.mScenEditorObsoleted && !w.rec(1001).f.mScenEditorObsoleted);
    w.publish();
    store::with(|store, _| {
        assert!(store.node_depends_on(w.tree, c, 1000));
        assert!(!store.node_depends_on(w.tree, c, 2000));
    });
}

#[test]
fn a_saved_tree_loads_and_applies_back() {
    let mut w = game();
    let t = w.t();
    tree_set_epoch_range(&mut w, t, 0, 2);
    tree_research(&mut w, t, 1000, None);
    w.rec(2000).f.mScenEditorObsoleted = true;
    w.rec(1001).f.mIsObsolete = true;
    w.rec(1).f.mCurrentSOL = 1;
    w.publish();
    assert_eq!(tree_save(&mut w, t), 0);
    // epochs, wonders, 4 ids (1000 researched, 1001 obsolete, 2000 editor, epoch 0 researched)
    let words: Vec<i32> = w.file.iter().copied().collect();
    assert_eq!(&words[..3], &[3, 1, 4]);
    assert_eq!(&words[3..19], &[1000, 1, 0, 0, 1001, 0, 1, 0, 2000, 0, 0, 1, 0, 1, 0, 0]);
    assert_eq!(&words[19..], &[0, 0, 2, 1, 1, 0]);
    let file = w.file.clone();

    let mut b = game();
    b.file = file;
    let bt = b.t();
    assert_eq!(tree_load(&mut b, bt, 0, 0x118), 0);
    assert!(b.with_tree(|t| t.mIsLoaded));
    let saved = b.saved_copy();
    assert_eq!(saved.researched, vec![0, 1000, 0]);
    assert_eq!(saved.obsolete, vec![1001]);
    assert_eq!(saved.editor_obsoleted, vec![2000]);
    assert_eq!(saved.sols, vec![(0, 1), (1, 1), (2, 0)]);
    assert!(!b.rec(1).f.mIsCountingSOL);
    tree_apply_saved_state(&mut b, bt, true, true);
    for id in [0, 1000, 1001, 2000] {
        assert_eq!(b.rec(id).f.mIsResearched, w.rec(id).f.mIsResearched, "{id}");
        assert_eq!(b.rec(id).f.mIsObsolete, w.rec(id).f.mIsObsolete, "{id}");
        assert_eq!(b.rec(id).f.mScenEditorObsoleted, w.rec(id).f.mScenEditorObsoleted, "{id}");
    }
    assert!(b.rec(1).f.mIsCountingSOL && b.rec(1).f.mIsAvailable);
    assert_eq!(b.log.last().unwrap(), "ui 1");
    assert_eq!(b.checksum().verified(), w.checksum().verified());
}

#[test]
fn saving_keeps_selected_ids_but_rereads_flags_after_file_callbacks() {
    let mut w = game();
    let tree = w.t();
    w.rec(1000).f.mIsResearched = true;
    w.unresearch_after_count = Some(1000);
    w.publish();
    assert_eq!(tree_save(&mut w, tree), 0);
    let header: Vec<_> = w.file.iter().take(7).copied().collect();
    assert_eq!(header, [3, 1, 1, 1000, 0, 0, 0]);
    assert!(!w.rec(1000).f.mIsResearched);
}

#[test]
fn old_saves_read_fourteen_epochs_and_a_failed_read_stops() {
    let mut w = game();
    let t = w.t();
    w.file = VecDeque::from(vec![3, 1, 0, 2, 0, 2, 7, 8, 9]);
    // 0.0xe9: 14 epochs asked, the tree's three read
    assert_eq!(tree_load(&mut w, t, 0, 0xe9), 0);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 2);
    assert_eq!(w.rec(2).f.mCurrentSOL, 9);
    assert_eq!(w.saved_copy().researched, vec![0, 1, 2]);
    // the wonders' read fails: nothing more
    let mut b = game();
    b.file = VecDeque::from(vec![3, 1, 0]);
    b.fail_read = Some(2);
    let bt = b.t();
    assert_eq!(tree_load(&mut b, bt, 0, 0x118), 1);
    assert!(!b.with_tree(|t| t.mIsLoaded));
}

#[test]
fn checksum_matches_the_weighted_sum() {
    let mut w = game();
    w.rec(1000).f.mIsResearched = true;
    w.rec(2000).f.mIsObsolete = true;
    let ids = [1000, 1001, 2000, 0, 1, 2];
    let entries: Vec<_> = ids
        .iter()
        .map(|&id| tree::EeTechChecksumEntry { id, researched: id == 1000, obsolete: id == 2000, pad: [0; 2] })
        .collect();
    assert_eq!(w.checksum().verified(), tree::checksum(&entries));
    // The map key still exists, but the record now names an unknown id.
    w.rec(1001).d.mID = 99999;
    let invalid = w.checksum();
    assert_eq!(invalid.missing, 1);
    assert_eq!(invalid.sum, tree::checksum(&entries).wrapping_add(99999 * 16));
}

#[test]
fn epochs_set_advance_and_nodes_wait_for_their_delay() {
    let mut w = game();
    let t = w.t();
    w.local = true;
    tree_set_epoch(&mut w, t, 1);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 1);
    assert!(w.log.contains(&"epoch stat 1".to_string()));
    assert!(w.log.contains(&"show epoch 1".to_string()));
    assert_eq!(w.log.last().unwrap(), "walk 7 1 0 1 1 -1");
    // never back
    w.log.clear();
    tree_set_epoch(&mut w, t, 0);
    assert_eq!(w.log.last().unwrap(), "walk 7 0 0 0 1 -1");
    tree_advance_epoch(&mut w, t);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 2);
    w.log.clear();
    tree_advance_epoch(&mut w, t);
    assert_eq!(w.log, vec!["begin", "walk 8 3 2 0 1 -1"]);
    tree_reset_epoch_range(&mut w, t, 1, 2);
    assert_eq!(w.with_tree(|t| t.mCurrentEpoch), 1);
    w.rec(2000).f.mResearchDelay = 2;
    tree_set_node_available(&mut w, 2000, false);
    assert!(w.rec(2000).f.mIsAvailable);
    w.rec(2000).f.mResearchDelay = 0;
    tree_set_node_available(&mut w, 2000, false);
    assert!(!w.rec(2000).f.mIsAvailable);
    assert_eq!(w.log.last().unwrap(), "walk 9 2000 0 1 1 2000");
}

#[test]
fn a_research_delay_counts_down_and_kinds_research_with_their_epoch() {
    let mut w = game();
    let n = w.nodes[0][&1000];
    w.rec(1000).f.mResearchDelay = 2;
    w.rec(1000).f.mIsAvailable = true;
    assert_eq!(node_research(&mut w, n, None), tree::RESULT_REFUSED);
    assert_eq!(w.rec(1000).f.mResearchDelay, 1);
    w.rec(1001).d.mKind = 7;
    w.rec(1001).d.mResearchedWithEpoch = true;
    let e = w.epochs[0];
    w.log.clear();
    epoch_research_kind(&mut w, e, 7, true);
    assert_eq!(w.log, vec!["begin", "step 1000 0", "step 1001 1", "research 1001", "walk 2 7 1 0 1 0"]);
}

#[test]
fn the_record_fills_the_node_and_the_epoch() {
    let r = EeTechTreeRecord {
        mID: 1203,
        mEpoch: 4,
        mObsoleteEpoch: 9,
        mCost2: 50,
        mCost3: 30,
        mCost4: 40,
        mCost5: 60,
        mCost6: 70,
        mPrerequisite2: 1100,
        mMakesUnit: 1,
        mObsoletedByDefault: 1,
        mRequiredSOL: 6,
        mCalamity: -1,
        ..Default::default()
    };
    let mut n = node_fields_new();
    let mut d = EeTechNodeDataFields { mCosts: [9; 7], ..Default::default() };
    fill_from_record(&mut n, &mut d, &r, false);
    assert_eq!(d.mCosts, [0, 0, 50, 30, 40, 60, 70]);
    assert!(d.mMakesUnit && d.mObsoletedByDefault && !d.mCountsTowardEpoch);
    assert_eq!(d.mCalamity, 0xffff_ffff);
    assert_eq!(n.mPrerequisiteFlags, 2 | 8 | 0x10);
    assert!(n.mScenEditorObsoleted && n.mIsAllowed);
    assert_eq!((n.mEpoch, n.mObsoleteEpoch, n.mRequiredSOL), (0, 9, 0));
    let mut e = node_fields_new();
    fill_from_record(&mut e, &mut d, &r, true);
    assert_eq!((e.mEpoch, e.mObsoleteEpoch, e.mRequiredSOL, e.mPrerequisiteFlags), (4, 9, 6, 0));
    assert!(!e.mScenEditorObsoleted);
}

#[test]
fn missing_player_cannot_receive_a_scenario_tree_effect() {
    use crate::units::player::PlayerQuery;
    let world = crate::World::new();
    assert_eq!(PlayerTechnology(1001).read(&world, 0), None);
    assert!(!LatestEffect { id: 1000, unit_type: 50, kind: 6 }.read(&world, 0));
}

#[test]
fn the_media_table_files_effects_by_unit_type() {
    let mut w = game();
    use crate::scenario::event::{EeScenarioEvEffect, EeScenarioEvent, EvTable};
    let mut world = crate::World::new();
    for (slot, unit_type) in [(5, 50), (6, 60)] {
        let mut class = crate::world::UnitClass::new();
        class.fields.mUnitType = unit_type;
        world.unit_classes_mut().insert(crate::ids::ClassId::new(slot), class);
    }
    let epochs = w.epochs.clone();
    w.with_tree_mut(|t| {
        t.mStartEpoch = 1;
        t.epochs_mut().extend(epochs);
    });
    let catalog = store::with_mut(|s| std::mem::take(&mut s.epochs));
    for (id, epoch) in [(1000, 0), (1001, 0), (2000, 1)] {
        store::with_mut(|s| s.register_node_epoch(id, epoch));
    }
    w.rec(2000).d.mUnitClass = 6;
    w.rec(1000).d.mResearchedEvent = 1;
    w.rec(1001).d.mResearchedEvent = 2;
    // Include a missing class, an invalid effect index and a truncated event.
    let events = EvTable::from_records(
        vec![
            EeScenarioEvent::default(),
            EeScenarioEvent { effects: vec![0, 1, 2, 3, -1], mNumEffects: 6, mID: 1 },
            EeScenarioEvent { effects: vec![0], mNumEffects: 1, mID: 2 },
        ],
        [[6, 5, 0], [0x11, 5, 0], [9, 0, 2000], [6, 9, 0]]
            .map(|[kind, class, technology]| EeScenarioEvEffect {
                mKind: kind,
                mUnitClass: class,
                mTechnology: technology,
                ..Default::default()
            })
            .to_vec(),
    );
    let effects = |t| store::with(|s, _| class_effects(s, t, world.unit_classes(), &events));
    let mut table = UnitClassTable::new();
    apply_class_effects(&mut table, effects(w.tree));
    assert_eq!(table[&50].techs[0], vec![1000, 1001]);
    assert_eq!(table[&50].techs[3], vec![1000]);
    assert_eq!(table[&60].technology, 1000);
    assert_eq!(table[&50].technology, tree::TECH_NONE);
    // 1001 comes later and is used (its epoch 0 before the start): 1000's model is not the latest
    let latest = |w: &mut World, id, unit_type| {
        store::with(|s, _| LatestEffect { id, unit_type, kind: 6 }.in_tree(s, w.tree, &table))
    };
    assert!(!latest(&mut w, 1000, 50));
    assert!(latest(&mut w, 1001, 50));
    w.rec(1001).f.mScenEditorObsoleted = true;
    assert!(latest(&mut w, 1000, 50));
    assert!(latest(&mut w, 1000, 51));
    assert!(later_effects(&table, 1000, 50, 0).is_none());
    // Rebuilding appends to existing media lists without clearing unrelated upgrades.
    table.get_mut(&50).unwrap().technology = 999;
    apply_class_effects(&mut table, effects(w.tree));
    store::with_mut(|s| s.epochs = catalog);
    assert_eq!(table[&50].techs[0], [1000, 1001, 1000, 1001]);
    assert_eq!(table[&50].technology, 999);
}

#[test]
fn assignment_copies_each_kinds_fields() {
    let src = EeTechNodeFields {
        mIsResearched: true,
        mIsObsolete: true,
        mIsAvailable: true,
        mPrerequisiteFlags: 6,
        mIsAllowed: false,
        mScenEditorObsoleted: true,
        mIsUnitMediaLoaded: true,
        mIsCountingSOL: true,
        mEpoch: 3,
        mObsoleteEpoch: 9,
        mResearchDelay: 2,
        mRequiredSOL: 4,
        mFirstNodeID: 3001,
        mCurrentSOL: 1,
        mNextEpoch: 4,
        mTitleID: 77,
        ..Default::default()
    };
    let base = EeTechNodeFields { mIsAllowed: true, mIsCountingSOL: true, mTitleID: 5, ..Default::default() };
    let mut node = base;
    assign(&mut node, &src, false);
    assert_eq!((node.mEpoch, node.mObsoleteEpoch, node.mResearchDelay, node.mPrerequisiteFlags), (3, 9, 2, 6));
    assert!(node.mIsResearched && node.mIsObsolete && node.mIsAvailable && !node.mIsAllowed);
    assert!(node.mScenEditorObsoleted && node.mIsUnitMediaLoaded && node.mIsCountingSOL);
    assert_eq!(
        (node.mRequiredSOL, node.mFirstNodeID, node.mCurrentSOL, node.mNextEpoch, node.mTitleID),
        (0, 0, 0, 0, 5)
    );
    let mut epoch = base;
    assign(&mut epoch, &src, true);
    assert_eq!((epoch.mRequiredSOL, epoch.mFirstNodeID, epoch.mCurrentSOL, epoch.mNextEpoch), (4, 3001, 1, 4));
    assert!(!epoch.mIsCountingSOL && !epoch.mScenEditorObsoleted && !epoch.mIsUnitMediaLoaded);
    assert_eq!((epoch.mResearchDelay, epoch.mTitleID), (0, 5));
}

#[test]
fn memory_file_round_trip_needs_only_the_selected_tree() {
    use crate::units::player_save::SaveCtx;
    use ee_base::fs::{spec::EeFsMemFileObj, EeFsMemFile};
    let id = store::new_tree();
    store::with_tree_mut(id, |tree| {
        tree.mCurrentEpoch = 2;
        tree.mStartEpoch = 1;
        tree.mEndEpoch = 4;
        tree.mEpochsBeforeWonders = 3;
    });
    let mut file = EeFsMemFileObj::new(EeFsMemFile::new(1000, true, 1));
    assert_eq!(save_player_tree(id, SaveCtx::from_ptr(&mut file)), 0);
    assert_eq!(file.state().position(), 24);
    file.state_mut().set_position(0, 0);
    let loaded = store::new_tree();
    assert_eq!(load_player_tree(loaded, SaveCtx::from_ptr(&mut file), crate::save_versions::CURRENT), 0);
    let result = store::remove_tree(loaded).unwrap();
    assert!(result.mIsLoaded);
    assert_eq!((result.mCurrentEpoch, result.mStartEpoch, result.mEndEpoch, result.mEpochsBeforeWonders), (2, 1, 4, 3));
    assert_eq!(result.mSaved.unwrap().researched, vec![0, 1, 2]);
    store::remove_tree(id);
}

#[test]
fn two_worlds_keep_staged_players_reloaded_catalogs_tree_walks_and_tech_costs_isolated() {
    use crate::ids::{ClassId, PlayerId};
    use crate::tech::civ::{EeTechCivCategory, EeTechCivLevel, UpgradePlan};
    use crate::tech::civilization::UpgradeBudget;
    use crate::tech::pricing::PreparedCost;
    use crate::tech::tech_ids::DatabaseEntry;
    use crate::units::player_objects::HumanPlayerHandle;
    use crate::units::player_save::SaveCtx;
    use crate::world::game_hooks::{GameWorld, WorldAccess};
    use crate::world::unit_class_fields::ButtonHandle;
    use crate::world::{Player, UnitClass, UnitClassUpgrade};
    use ee_base::fs::{spec::EeFsMemFileObj, EeFsMemFile};
    use std::sync::{Arc, Mutex};

    struct TestOwner(Mutex<WorldAccess>);
    impl TestOwner {
        fn new() -> Self {
            Self(Mutex::new(WorldAccess::new(crate::World::new())))
        }
    }
    impl GameWorld for TestOwner {
        fn read(&self, caller: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.lock().unwrap().read(caller, f);
        }
        fn write(&self, caller: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.lock().unwrap().write(caller, f);
        }
    }

    #[derive(Clone, Default)]
    struct RecordingGame {
        researched: Arc<Mutex<Vec<(TechTreeId, i32)>>>,
    }
    impl std::fmt::Debug for RecordingGame {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("RecordingGame")
        }
    }
    impl TechGame for RecordingGame {
        fn trigger(&self, _: TechTreeId, _: i32, _: i32, _: Option<crate::ids::UnitId>) {}
        fn update_interface(&self, _: TechTreeId, _: bool) {}
        fn on_researched(&self, tree: TechTreeId, id: i32) {
            self.researched.lock().unwrap().push((tree, id));
        }
        fn count_research(&self, _: TechTreeId) {}
        fn count_epoch(&self, _: TechTreeId) {}
        fn set_epoch_stat(&self, _: TechTreeId, _: i32) {}
        fn unload_unit_media(&self, _: TechTreeId, _: i32) {}
        fn is_local(&self, _: TechTreeId) -> bool {
            false
        }
        fn show_epoch_name(&self, _: TechTreeId, _: i32) {}
        fn verify_failed(&self, line: i32) {
            panic!("unexpected tech verify failure at {line}");
        }
        fn media(&self, _: &crate::tech::area_records::AreaRecords, _: usize, _: Media, _: i32, _: bool) {}
    }

    fn install_catalog(world: &mut crate::World, base_food: i32, civ_base_cost: i32, title: i32) {
        world.unload_technology_database();
        let store = world.tech_mut();
        let global = store.global_tree();
        store.begin_database();
        for epoch_id in [0, 1] {
            let epoch = store.prepare_epoch(global, epoch_id as usize);
            store.load_database_epoch(
                epoch,
                DatabaseEntry {
                    record: EeTechTreeRecord {
                        mID: epoch_id,
                        mEpoch: epoch_id,
                        mObsoleteEpoch: 14,
                        mRequiredSOL: 1,
                        mTitleID: title + epoch_id,
                        mCost2: 500 + base_food,
                        ..Default::default()
                    },
                    classes: Vec::new(),
                    button: ButtonHandle::NONE,
                },
            );
            if epoch_id == 0 {
                let node = store.prepare_node(epoch);
                store.load_database_node(
                    node,
                    DatabaseEntry {
                        record: EeTechTreeRecord {
                            mID: 1074,
                            mObsoleteEpoch: 14,
                            mCost2: base_food,
                            mFactor1: 0.5,
                            mUnitClass: 1,
                            mMakesUnit: 1,
                            mCountsTowardEpoch: 1,
                            mAvailableWithEpoch: 1,
                            mKind: 2,
                            mPrerequisite1: 0,
                            mPrerequisite2: -1,
                            mPrerequisite3: -1,
                            mPrerequisite4: -1,
                            ..Default::default()
                        },
                        classes: vec![1, 2],
                        button: ButtonHandle::NONE,
                    },
                );
                store.index_database_node(epoch, 0, node);
            }
        }
        store.finish_database(global, 2);
        let civ = store.civ_mut();
        civ.categories = vec![EeTechCivCategory { mNameID: title, mCost: 10, mUnitSet: 0, ..Default::default() }];
        civ.levels = vec![vec![EeTechCivLevel { mValue: 0.25, mBonus: civ_base_cost as f32 / 100.0 }]];
    }

    fn setup_players(
        world: &mut crate::World,
        game: Arc<dyn TechGame>,
        live_scale: f32,
        staged_scale: f32,
    ) -> (u64, TechTreeId, u64, TechTreeId) {
        let mut building = UnitClass::new();
        building.fields.mCategory = crate::unit_ids::EEUnitCategory::kUnitCategoryBuilding as u32;
        building.fields.mDomains = 1;
        building.fields.mCanSetRallyPoint = true;
        world.unit_classes_mut().insert(ClassId::new(1), building);

        let make_player = |world: &mut crate::World, scale: f32, points: u32| {
            let mut up = UnitClassUpgrade::new(Some(ClassId::new(1)));
            up.fields.mCostScale = scale;
            let up_handle = world.register_upgrade(up);
            let tree = world.tech_mut().create_player_tree(Some(game.clone()));
            assert!(world.tech_mut().begin_copy(tree).is_none());
            let mut pl = Box::new(Player::new());
            pl.rts.mPlayerID = 1;
            pl.fields.mJITManufacturing = false;
            pl.civilization.mAvailablePoints = points;
            pl.objects.upgrades = vec![0, up_handle];
            pl.objects.mTechnologies = Some(tree);
            (pl, tree)
        };

        let slot = PlayerId::new(1).unwrap();
        let (live_box, live_tree) = make_player(world, live_scale, 40);
        let live_handle = live_box.as_handle();
        world.set_player(slot, live_box);
        world.tech_mut().tree_fields_mut(live_tree).mPlayerIndex = 1;

        let (staged_box, staged_tree) = make_player(world, staged_scale, 40);
        let staged_handle = world.register_unplaced_player(staged_box);
        let tf = world.tech_mut().tree_fields_mut(staged_tree);
        tf.mPlayerIndex = 1;
        tf.mPlayer = HumanPlayerHandle::from_raw(staged_handle as usize);

        (live_handle, live_tree, staged_handle, staged_tree)
    }

    let first_game = Arc::new(RecordingGame::default());
    let second_game = Arc::new(RecordingGame::default());
    let first = TestOwner::new();
    let second = TestOwner::new();
    let first_owner: &dyn GameWorld = &first;
    let second_owner: &dyn GameWorld = &second;

    // Load an initial catalog into `first`, then reload a different catalog with the same IDs.
    first_owner.update(|w| install_catalog(w, 60, 15, 41000));
    first_owner.update(|w| install_catalog(w, 100, 35, 42000));
    second_owner.update(|w| install_catalog(w, 240, 25, 43000));

    let (first_live, first_live_tree, first_staged, first_staged_tree) =
        first_owner.update(|w| setup_players(w, first_game.clone(), 1.5, 2.0));
    let (second_live, second_live_tree, second_staged, second_staged_tree) =
        second_owner.update(|w| setup_players(w, second_game.clone(), 0.5, 3.0));
    // Identical arena indices in independent worlds must stay strictly isolated.
    assert_eq!(first_live_tree, second_live_tree);
    assert_eq!(first_staged_tree, second_staged_tree);

    // Interleave tree walks across the two independent worlds without touching any global world.
    TreeWalk::in_owner(first_game.as_ref(), first_owner, first_live_tree).set_epoch(0);
    TreeWalk::in_owner(second_game.as_ref(), second_owner, second_live_tree).set_epoch(0);
    TreeWalk::in_owner(first_game.as_ref(), first_owner, first_live_tree).research(1074, None);

    first_owner.inspect(|w| {
        let live_node = w.tech().tree_get(first_live_tree, 1074).unwrap();
        let staged_node = w.tech().tree_get(first_staged_tree, 1074).unwrap();
        assert!(w.tech().fields(live_node).mIsResearched);
        assert!(!w.tech().fields(staged_node).mIsResearched);
        assert_eq!(w.tech().epoch_title_id(0), 42000);
        // Live player scales reloaded food cost 100 by 1.5 (= 150) for class 1, and class-2 table 50 by 1.5 (= 75).
        assert_eq!(PreparedCost::in_world(w, live_node, 1).resource(2, 1.0), 150);
        assert_eq!(PreparedCost::in_world(w, live_node, 2).resource(2, 1.0), 75);
        // Staged player in the same slot index uses its own upgrade scale (2.0 -> 200), not the live player's.
        assert_eq!(PreparedCost::in_world(w, staged_node, 1).resource(2, 1.0), 200);
        assert_eq!(UpgradeBudget::snapshot_in(w, first_live).unwrap().quote(1, true), (true, 35));
        assert_eq!(UpgradeBudget::snapshot_in(w, first_staged).unwrap().quote(1, true), (true, 35));
        assert!(UpgradePlan::in_world(w, 1).targets.is_some());
    });

    second_owner.inspect(|w| {
        let live_node = w.tech().tree_get(second_live_tree, 1074).unwrap();
        let staged_node = w.tech().tree_get(second_staged_tree, 1074).unwrap();
        // Researching 1074 in `first` must not affect `second`, even though tree/node IDs match.
        assert!(!w.tech().fields(live_node).mIsResearched);
        assert!(!w.tech().fields(staged_node).mIsResearched);
        assert_eq!(w.tech().epoch_title_id(0), 43000);
        // `second` uses its own catalog (240) and its own live (0.5 -> 120) vs staged (3.0 -> 720) scales.
        assert_eq!(PreparedCost::in_world(w, live_node, 1).resource(2, 1.0), 120);
        assert_eq!(PreparedCost::in_world(w, staged_node, 1).resource(2, 1.0), 720);
        assert_eq!(UpgradeBudget::snapshot_in(w, second_live).unwrap().quote(1, true), (true, 25));
        assert_eq!(UpgradeBudget::snapshot_in(w, second_staged).unwrap().quote(1, true), (true, 25));
    });

    // Save from `first` and load into `second`'s staged tree through explicit owners.
    let mut file = EeFsMemFileObj::new(EeFsMemFile::new(1000, true, 1));
    assert_eq!(save_player_tree_in(first_owner, first_live_tree, SaveCtx::from_ptr(&mut file)), 0);
    file.state_mut().set_position(0, 0);
    assert_eq!(
        load_player_tree_in(
            second_owner,
            second_staged_tree,
            SaveCtx::from_ptr(&mut file),
            crate::save_versions::CURRENT
        ),
        0
    );
    TreeWalk::in_owner(second_game.as_ref(), second_owner, second_staged_tree).apply_saved_state(false, true);
    second_owner.inspect(|w| {
        let live_node = w.tech().tree_get(second_live_tree, 1074).unwrap();
        let staged_node = w.tech().tree_get(second_staged_tree, 1074).unwrap();
        assert!(!w.tech().fields(live_node).mIsResearched);
        assert!(w.tech().fields(staged_node).mIsResearched);
    });
}

#[test]
fn bound_walks_scenario_tech_mutations_tech_ids_and_civ_tables_stay_isolated_across_worlds() {
    use crate::ids::{ClassId, PlayerId};
    use crate::tech::civ::{EeTechCivCategory, EeTechCivEntry, EeTechCivLevel, UpgradePlan};
    use crate::tech::tech_ids::DatabaseEntry;
    use crate::units::rust_goal::GoalOp;
    use crate::units::tech_cases::{goal_in, research_unit_in, GoalCall};
    use crate::world::game_hooks::{GameWorld, WorldAccess};
    use crate::world::unit_class_fields::ButtonHandle;
    use crate::world::{Player, PlayerView, Unit, UnitClass};
    use std::sync::{Arc, Mutex};

    struct TestOwner(Mutex<WorldAccess>);
    impl TestOwner {
        fn new() -> Self {
            Self(Mutex::new(WorldAccess::new(crate::World::new())))
        }
    }
    impl GameWorld for TestOwner {
        fn read(&self, caller: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.lock().unwrap().read(caller, f);
        }
        fn write(&self, caller: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.lock().unwrap().write(caller, f);
        }
    }

    #[derive(Clone, Default)]
    struct TraceGame(Arc<Mutex<Vec<i32>>>);
    impl std::fmt::Debug for TraceGame {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("TraceGame")
        }
    }
    impl TechGame for TraceGame {
        fn trigger(&self, _: TechTreeId, _: i32, _: i32, _: Option<crate::ids::UnitId>) {}
        fn update_interface(&self, _: TechTreeId, _: bool) {}
        fn on_researched(&self, _: TechTreeId, id: i32) {
            self.0.lock().unwrap().push(id);
        }
        fn count_research(&self, _: TechTreeId) {}
        fn count_epoch(&self, _: TechTreeId) {}
        fn set_epoch_stat(&self, _: TechTreeId, _: i32) {}
        fn unload_unit_media(&self, _: TechTreeId, _: i32) {}
        fn is_local(&self, _: TechTreeId) -> bool {
            false
        }
        fn show_epoch_name(&self, _: TechTreeId, _: i32) {}
        fn verify_failed(&self, line: i32) {
            panic!("unexpected tech verify failure at {line}");
        }
        fn media(&self, _: &crate::tech::area_records::AreaRecords, _: usize, _: Media, _: i32, _: bool) {}
    }

    fn build_world(
        world: &mut crate::World,
        game: Arc<dyn TechGame>,
        published_epoch_count: i32,
        late_epoch: i32,
        title_base: i32,
        civ_cost: i32,
        civ_value: f32,
    ) -> (u64, u64, TechTreeId, TechNodeId, TechNodeId) {
        let epoch_slots = 4usize;
        let store = world.tech_mut();
        let global = store.global_tree();
        store.begin_database();
        for epoch_id in 0..epoch_slots {
            let epoch = store.prepare_epoch(global, epoch_id);
            store.load_database_epoch(
                epoch,
                DatabaseEntry {
                    record: EeTechTreeRecord {
                        mID: epoch_id as i32,
                        mEpoch: epoch_id as i32,
                        mObsoleteEpoch: published_epoch_count - 1,
                        mRequiredSOL: 1,
                        mTitleID: title_base + epoch_id as i32,
                        ..Default::default()
                    },
                    classes: Vec::new(),
                    button: ButtonHandle::NONE,
                },
            );
            if epoch_id == 0 {
                for (id, prereq1, with_epoch) in [(1074, 0, 1), (2080, 9999, 0)] {
                    let node = store.prepare_node(epoch);
                    store.load_database_node(
                        node,
                        DatabaseEntry {
                            record: EeTechTreeRecord {
                                mID: id,
                                mObsoleteEpoch: published_epoch_count - 1,
                                mUnitClass: 1,
                                mAvailableWithEpoch: with_epoch,
                                mKind: 2,
                                mPrerequisite1: prereq1,
                                ..Default::default()
                            },
                            classes: vec![1],
                            button: ButtonHandle::NONE,
                        },
                    );
                    store.index_database_node(epoch, 0, node);
                }
            } else if epoch_id == epoch_slots - 1 {
                let late = store.prepare_node(epoch);
                store.load_database_node(
                    late,
                    DatabaseEntry {
                        record: EeTechTreeRecord {
                            mID: 9090,
                            mObsoleteEpoch: published_epoch_count - 1,
                            mUnitClass: 1,
                            mAvailableWithEpoch: 1,
                            mKind: 2,
                            mPrerequisite1: -1,
                            mPrerequisite2: -1,
                            mPrerequisite3: -1,
                            mPrerequisite4: -1,
                            ..Default::default()
                        },
                        classes: vec![1],
                        button: ButtonHandle::NONE,
                    },
                );
                store.index_database_node(epoch, epoch_id as i32, late);
            }
        }
        store.register_node_epoch(9090, late_epoch);
        store.finish_database(global, epoch_slots as i32);
        {
            let civ = store.civ_mut();
            civ.categories =
                vec![EeTechCivCategory { mNameID: title_base, mCost: civ_cost, mUnitSet: 0, ..Default::default() }];
            civ.levels = vec![vec![EeTechCivLevel { mValue: civ_value, mBonus: 0.1 }]];
            civ.civilizations = vec![EeTechCivEntry { mNameID: title_base + 99, ..Default::default() }];
        }

        let mut cls = UnitClass::new();
        cls.fields.mTechnology = 2080;
        world.unit_classes_mut().insert(ClassId::new(1), cls);

        let tree = world.tech_mut().create_player_tree(Some(game));
        assert!(world.tech_mut().begin_copy(tree).is_none());
        world.tech_mut().epochs.count = published_epoch_count;
        let slot = PlayerId::new(1).unwrap();
        let mut pl = Box::new(Player::new());
        pl.rts.mPlayerID = 1;
        pl.objects.mTechnologies = Some(tree);
        let player_handle = pl.as_handle();
        world.set_player(slot, pl);
        world.tech_mut().tree_fields_mut(tree).mPlayerIndex = 1;

        let mut unit = Unit::new(true);
        unit.rts.mUnitID = 77;
        unit.rts.mPlayer = Some(slot);
        unit.unit.mUnitClass = Some(ClassId::new(1));
        unit.complex.mCurrentResearch = 1074;
        let (_, unit_handle) = world.units_mut().insert(Box::new(unit), true);

        let n1074 = world.tech().tree_get(tree, 1074).unwrap();
        let n2080 = world.tech().tree_get(tree, 2080).unwrap();
        (player_handle, unit_handle, tree, n1074, n2080)
    }

    let first_game = Arc::new(TraceGame::default());
    let second_game = Arc::new(TraceGame::default());
    let first = TestOwner::new();
    let second = TestOwner::new();
    let first_owner: &dyn GameWorld = &first;
    let second_owner: &dyn GameWorld = &second;

    let (p1, u1, t1, n1_1074, n1_2080) =
        first_owner.update(|w| build_world(w, first_game.clone(), 4, 3, 51000, 15, 0.25));
    let (p2, u2, t2, n2_1074, n2_2080) =
        second_owner.update(|w| build_world(w, second_game.clone(), 6, 5, 61000, 45, 0.75));
    // Identical arena IDs across independent worlds.
    assert_eq!(t1, t2);
    assert_eq!(n1_1074, n2_1074);
    assert_eq!(n1_2080, n2_2080);

    // 1. Verify per-world tech_ids & civ catalog isolation and ai::units_tech::player_node_in.
    first_owner.inspect(|w| {
        let s = w.tech();
        assert_eq!(s.epoch_count(), 4);
        assert!(s.is_epoch_id(3) && !s.is_epoch_id(4));
        assert_eq!(s.epoch_of(9090), 3);
        assert_eq!(s.epoch_title_id(0), 51000);
        let info = s.civ_tables().upgrade_info(0, 1).unwrap();
        assert_eq!((info.name_id, info.step, info.level.mValue), (51000, 15, 0.25));
        assert_eq!(s.civ_tables().premade_civilizations()[0].mNameID, 51099);
        assert!(UpgradePlan::in_world(w, 1).targets.is_some());
        let pv = PlayerView::from_world(w, PlayerId::new(1).unwrap()).unwrap();
        assert_eq!(pv.tech_tree_in(w).unwrap().node(1074).map(|n| n.node_id()), Some(n1_1074));
    });
    second_owner.inspect(|w| {
        let s = w.tech();
        assert_eq!(s.epoch_count(), 6);
        assert!(s.is_epoch_id(5) && !s.is_epoch_id(6));
        assert_eq!(s.epoch_of(9090), 5);
        assert_eq!(s.epoch_title_id(0), 61000);
        let info = s.civ_tables().upgrade_info(0, 1).unwrap();
        assert_eq!((info.name_id, info.step, info.level.mValue), (61000, 45, 0.75));
        assert_eq!(s.civ_tables().premade_civilizations()[0].mNameID, 61099);
        assert!(UpgradePlan::in_world(w, 1).targets.is_some());
        let pv = PlayerView::from_world(w, PlayerId::new(1).unwrap()).unwrap();
        assert_eq!(pv.tech_tree_in(w).unwrap().node(1074).map(|n| n.node_id()), Some(n2_1074));
    });

    // 2. Exercise BoundTree::walk_in across scenario event / technology effect paths on `first` only.
    let bound_first = first_owner.inspect(|w| BoundTree::resolve(w, t1).unwrap());
    let bound_second = second_owner.inspect(|w| BoundTree::resolve(w, t2).unwrap());
    bound_first.walk_in(first_owner).set_epoch(0);
    bound_second.walk_in(second_owner).set_epoch(0);

    // Scenario technology-effect sequence on `first` (epoch range, editor-obsoleted, obsolete, prerequisite, research).
    bound_first.walk_in(first_owner).reset_epoch_range(0, 3);
    bound_first.walk_in(first_owner).set_editor_obsoleted(n1_1074, true, false);
    assert!(first_owner.inspect(|w| w.tech().fields(n1_1074).mScenEditorObsoleted));
    assert!(!second_owner.inspect(|w| w.tech().fields(n2_1074).mScenEditorObsoleted));

    first_owner.update(|w| {
        let count = w.tech().epoch_count();
        let f = w.tech_mut().fields_mut(n1_1074);
        f.mEpoch = 0;
        f.mObsoleteEpoch = count;
    });
    bound_first.walk_in(first_owner).set_editor_obsoleted(n1_1074, false, false);
    bound_first.walk_in(first_owner).set_obsolete(n1_1074, false);
    bound_first.walk_in(first_owner).make_available(n1_1074);
    assert_eq!(bound_first.walk_in(first_owner).research_node_now(n1_1074), tree::RESULT_RESEARCHED);

    // Satisfy scenario prerequisite 9999 for 2080 in `first` only; `second` keeps 2080 unavailable.
    bound_first.walk_in(first_owner).require(2080, 9999);
    assert_eq!(
        goal_in(Some(first_owner), GoalCall { op: GoalOp::PlayerTechAvailable, a: p1, b: 0, arg: 2080 }),
        Some(1)
    );
    assert_eq!(
        goal_in(Some(second_owner), GoalCall { op: GoalOp::PlayerTechAvailable, a: p2, b: 0, arg: 2080 }),
        Some(0)
    );
    assert_eq!(
        goal_in(Some(second_owner), GoalCall { op: GoalOp::PlayerTechAvailable, a: p2, b: 0, arg: 1074 }),
        Some(1)
    );

    // Obsoleting 1074 and 2080 in `second` refuses research there while `first` researches 2080.
    bound_second.walk_in(second_owner).make_obsolete(1074);
    bound_second.walk_in(second_owner).make_obsolete(2080);
    research_unit_in(second_owner, u2, 2080);
    assert!(!second_owner.inspect(|w| w.tech().fields(n2_2080).mIsResearched));
    assert_eq!(goal_in(Some(first_owner), GoalCall { op: GoalOp::ResearchClass, a: p1, b: u1, arg: 0 }), Some(0));

    first_owner.inspect(|w| {
        assert_eq!(w.tech().fields(n1_1074).mObsoleteEpoch, 4);
        assert!(w.tech().fields(n1_1074).mIsResearched);
        assert!(!w.tech().fields(n1_1074).mIsObsolete);
        assert!(w.tech().fields(n1_2080).mIsResearched);
    });
    second_owner.inspect(|w| {
        assert_eq!(w.tech().fields(n2_1074).mObsoleteEpoch, 5);
        assert!(!w.tech().fields(n2_1074).mIsResearched);
        assert!(w.tech().fields(n2_1074).mIsObsolete);
        assert!(!w.tech().fields(n2_2080).mIsResearched);
    });
    assert_eq!(*first_game.0.lock().unwrap(), vec![0, 1074, 2080]);
    assert_eq!(*second_game.0.lock().unwrap(), vec![0]);
}
