//! The tech tree's loads and copies in Rust (game core lane, round 10; was EETechTree.cpp's constructor, SumCosts'
//! TSUM capture and operator=, EETechTreeEpoch.cpp's Load, GetBuildTime and operator=, EETechTreeNode.cpp's
//! destructor, ClearClassCosts, Unload, Load, NeedsUnitMedia, SetButton and operator=): the tech tree file's epoch
//! blocks and node records into the C++ nodes (the record's fill and the class cost tables are ee_sim tech's), the
//! trees' deep copies (the node data stays shared), the nodes' release. Each C++ call or member is a case of
//! EETechTreeEpoch.cpp's `EECore10OpB7` or of round 9's tech host (`Tk` ops); the methods forward here.
//!
//! Simulation code (RUST_PLAN 2.1): the loads and copies are the C++'s, call for call; TSUM and TNMT are written
//! where the C++ wrote them.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::cell::Cell;
use std::ffi::c_void;

use ee_sim::ids::TechNodeId;
use ee_sim::tech::capture_rec::ee_tech_capture_walk_begin;
use ee_sim::tech::ffi::{ee_tech_epoch_build_time, ee_tech_needs_unit_media};
use ee_sim::tech::nodes::{
    assign as ee_tech_node_assign, ee_tech_walk_tree, fill_from_record, EeTechHostIo, EeTechNodeDataFields,
    EeTechNodeFields, EeTechTreeOp, EeTechTreeRecord, EE_TECH_HOST_READ_BOOL, EE_TECH_HOST_READ_LONG,
    EE_TECH_HOST_WRITE_BOOL, EE_TECH_HOST_WRITE_LONG,
};
use ee_sim::tech::nodes_capture::ee_tech_capture_node_walk;
use ee_sim::tech::store;
use ee_sim::tech::tech_ids::{ee_tech_epoch_count, ee_tech_epoch_of, ee_tech_register_node, ee_tech_set_epoch_title};
use ee_sim::tech::tree::{class_cost_factor, class_costs};

use super::host::{
    ee_gamecpp_tech_epoch_delete_nodes, ee_gamecpp_tech_host, ee_gamecpp_tech_sum_costs, epoch_insert, epoch_nodes,
    tree_player,
};
use super::objects as ob;
use crate::gamecpp::persistent::Pf;
use crate::gamecpp::{h, O, P};

/// `kErrorOK`.
const TB_OK: i64 = 0;
/// `kTechFirstNodeID` (static_assert'd in EETechTreeEpoch.cpp): the first id of a node (an epoch's ids are below).
const TB_FIRST_NODE_ID: i32 = 1000;
/// `IDS_PREHISTORIC_AGE`: a new tree's epoch title.
const TB_PREHISTORIC_AGE: i32 = 30145;

/// The tree's player index (`mPlayerIndex`).
pub(crate) fn player_index(tree: P) -> i32 {
    ob::with_tree(tree, |t| t.mPlayerIndex)
}

/// The tree's player pointer (`mPlayer`; 0 when none is set).
pub(crate) fn player_pointer(tree: P) -> P {
    ob::with_tree(tree, |t| t.mPlayer.raw() as P)
}

pub(crate) fn data_of(node: TechNodeId) -> EeTechNodeDataFields {
    ob::nd(node)
}

pub(crate) fn node_record(node: TechNodeId) -> EeTechNodeFields {
    ob::nf(node)
}

/// The node's unit classes (its data's; none without data).
fn unit_classes(node: TechNodeId) -> Vec<u32> {
    store::with(|s| s.node_data(node).map_or_else(Vec::new, |d| d.unit_classes().to_vec()))
}

/// The record and the unit classes of a node or an epoch, after `mData` is made: the record read, the unit class
/// count (its status the result) and each class read, the record's fields filled in.
fn read_record(node: TechNodeId, file: P, epoch: bool) -> (EeTechTreeRecord, i64) {
    let mut record = EeTechTreeRecord::default();
    let f = Pf(file);
    f.read_chars(&mut record as *mut EeTechTreeRecord as *mut u8, std::mem::size_of::<EeTechTreeRecord>() as u32);
    let mut count: u32 = 0;
    let result = f.read_ulong(&mut count);
    // each class read in place (its read's result ignored, as the original's)
    let mut classes: Vec<u32> = vec![0; count as usize];
    for class in classes.iter_mut() {
        f.read_ulong(class);
    }
    store::with_mut(|s| {
        let (n, d) = s.node_and_data_mut(node).expect("the node's new data");
        d.classes.classes = classes;
        fill_from_record(n, &mut d.fields, &record, epoch);
    });
    (record, result)
}

/// EETechTreeNode::Load: the node's record from the tech tree file, a cost table per unit class scaled by its
/// factor, its epoch and its button.
pub fn ee_gamecpp_tech_node_load(node: TechNodeId, file: *mut c_void, tree: *mut c_void) -> i32 {
    let file = file as P;
    ob::data_new(node);
    ob::set_tree(node, tree as P);
    let (record, result) = read_record(node, file, false);
    let data = data_of(node);
    let classes = unit_classes(node);
    for (k, &class) in classes.iter().enumerate() {
        // the k-th class's table: every cost times the record's factor of that class (ee_tech class_costs)
        let base: [i32; 7] = std::array::from_fn(|r| data.mCosts[r]);
        let factors = [record.mFactor1, record.mFactor2, record.mFactor3, record.mFactor4];
        let table = class_costs(&base, class_cost_factor(k as u32, &factors));
        // the map's insert: keyed by the class as a long, a key already there kept
        ob::update_data(node, |d| {
            let costs = &mut d.classes.costs;
            if !costs.iter().any(|&(key, _)| key == class as i32) {
                costs.push((class as i32, table));
            }
        });
    }
    // a node's epoch: set by its epoch's Load (the block holding it)
    let epoch = ee_tech_epoch_of(data.mID as i32) as i32;
    ob::update(node, |n| n.mEpoch = epoch);
    ob::set_button_id(node, record.mButton as i32);
    result as i32
}

/// EETechTreeEpoch::Load: the epoch's record and its tech nodes from the tech tree file (nodes with epoch ids are
/// dropped).
pub fn ee_gamecpp_tech_epoch_load(epoch: TechNodeId, file: *mut c_void, tree: *mut c_void) -> i32 {
    let file = file as P;
    let tree = tree as P;
    ob::set_tree(epoch, tree);
    ob::data_new(epoch);
    let mut node_count: u32 = 0;
    Pf(file).read_ulong(&mut node_count);
    let (record, mut result) = read_record(epoch, file, true);
    let data = data_of(epoch);
    if tree == ob::global_tree() {
        // the epochs' titles (EEEpochTitleID: ee_sim tech tech_ids.rs)
        ee_tech_set_epoch_title(data.mID as i32, node_record(epoch).mTitleID as i32);
    }
    ob::set_button_id(epoch, record.mButton as i32);
    if result == TB_OK {
        for _ in 0..node_count {
            if result != TB_OK {
                break;
            }
            let node = ob::node_new();
            result = ee_gamecpp_tech_node_load(node, file as *mut c_void, ob::tree_of(epoch) as *mut c_void) as i64;
            let id = data_of(node).mID;
            if result == TB_OK && id >= TB_FIRST_NODE_ID {
                // the node belongs to the epoch whose block holds it (the original: id / 1000 - 1)
                ob::update(node, |n| n.mEpoch = data.mID);
                ee_tech_register_node(id as i32, data.mID as i32);
                epoch_insert(epoch, node);
            } else {
                ee_gamecpp_tech_node_unload(node);
                ob::node_delete(node);
            }
        }
    }
    result as i32
}

/// EETechTreeNode::operator=: another node's state, its data (with its class cost tables) shared.
pub fn ee_gamecpp_tech_node_assign(n: TechNodeId, o: TechNodeId) {
    if n != o {
        // the record's fields: ee_tech nodes.rs assign (the original's copy of mData->mMakesUnit onto the same
        // shared data was a self-assignment, dropped); the shared block already holds the class cost tables
        ob::share(n, o);
        let other = ob::nf(o);
        ob::update(n, |f| ee_tech_node_assign(f, &other, false));
    }
}

/// EETechTreeEpoch::operator=: another epoch's state, its nodes deep-copied for this epoch's tree (the node data
/// stays shared).
pub fn ee_gamecpp_tech_epoch_assign(e: TechNodeId, o: TechNodeId) {
    ob::share(e, o);
    if e != o {
        let other = ob::nf(o);
        ob::update(e, |f| ee_tech_node_assign(f, &other, true));
    }
    ee_gamecpp_tech_epoch_delete_nodes(e, false);
    for node in epoch_nodes(o) {
        let copy = ob::node_new();
        ee_gamecpp_tech_node_assign(copy, node);
        ob::set_tree(copy, ob::tree_of(e));
        epoch_insert(e, copy);
    }
}

/// The EETechTree constructor's body: every epoch, the prehistoric one current, the end the last.
pub fn ee_gamecpp_tech_tree_init(tree: *mut c_void) {
    let tree = tree as P;
    let end_epoch = ee_tech_epoch_count() as i32 - 1;
    ob::with_tree_mut(tree, |t| {
        t.mCurrentEpoch = 0;
        t.mStartEpoch = 0;
        t.mEndEpoch = end_epoch;
        t.mMediaID = 0;
        t.mEpochNameID = TB_PREHISTORIC_AGE;
        t.mIsLoaded = false;
        t.mSaved = None;
        t.mEpochsBeforeWonders = 1;
        t.mPlayerIndex = 0;
        t.mPlayer = ee_sim::units::player_objects::HumanPlayerHandle::NONE;
        t.mEpochs = None;
    });
    ob::epochs_resize(tree, ee_tech_epoch_count() as i64);
}

/// EETechTree::operator=: another tree's epochs (deep copies), epoch range and player; the copy is not loaded.
pub(crate) fn ee_gamecpp_tech_tree_assign(tree: *mut c_void, other: *const c_void) -> *mut c_void {
    let (t, o) = (tree as P, other as P);
    let (cur, start, end, idx, pl) =
        ob::with_tree(o, |of| (of.mCurrentEpoch, of.mStartEpoch, of.mEndEpoch, of.mPlayerIndex, of.mPlayer));
    ob::with_tree_mut(t, |tf| {
        tf.mCurrentEpoch = cur;
        tf.mStartEpoch = start;
        tf.mEndEpoch = end;
        tf.mPlayerIndex = idx;
        tf.mPlayer = pl;
    });
    let count = ob::epoch_count(o);
    ob::epochs_resize(t, count);
    for i in 0..count {
        let epoch = ob::epoch_at(t, i);
        ob::set_tree(epoch, t);
        ee_gamecpp_tech_epoch_assign(epoch, ob::epoch_at(o, i));
    }
    ob::with_tree_mut(t, |tf| tf.mIsLoaded = false);
    tree
}

/// EETechTree::SetPlayer: the tree's player and, for a player, its index.
pub(crate) fn ee_gamecpp_tech_set_player(tree: *mut c_void, player: *mut c_void) {
    let handle = ee_sim::units::player_objects::HumanPlayerHandle::from_ptr(player.cast());
    ob::with_tree_mut(tree as P, |t| t.mPlayer = handle);
    if !player.is_null() {
        let index = ob::player_id(player as P) as i32;
        ob::with_tree_mut(tree as P, |t| t.mPlayerIndex = index);
    }
}

/// The node's destructor (`destroy`: its unit media unloaded when loaded and its unit classes given their default
/// buttons back) and ClearClassCosts (the class cost tables freed).
pub fn ee_gamecpp_tech_node_free(n: TechNodeId, destroy: bool) {
    if destroy {
        let tree = ob::tree_of(n);
        if node_record(n).mIsUnitMediaLoaded {
            let player = tree_player(tree);
            if player != 0 {
                h(O::PlUnloadClassMedia, player, &[data_of(n).mUnitClass as i64]);
            }
        }
        if ob::has_data(n) {
            for class in unit_classes(n) {
                let player = tree_player(tree);
                if player != 0 {
                    swap_button(player, class, ob::button(n) as u64, 0);
                }
            }
        }
    }
    if ob::has_data(n) {
        ob::update_data(n, |d| d.classes.costs.clear());
    }
}

/// Player `player`'s swap of unit class `class`'s button `old` for `new` (0: none; the player's
/// `EE_UNITS_PLAYER_DO_SWAP_BUTTONS`).
fn swap_button(player: P, class: u32, old: u64, new: i64) {
    use ee_sim::units::player_body::{game::ee_units_player_body, EE_UNITS_PLAYER_DO_SWAP_BUTTONS};
    // SAFETY: the node's tree's live player and its class's buttons
    ee_units_player_body(player as *mut c_void, EE_UNITS_PLAYER_DO_SWAP_BUTTONS, old, class as i64, new, 0.0);
}

/// EETechTreeNode::Unload: the node's data deleted; 0.
pub fn ee_gamecpp_tech_node_unload(node: TechNodeId) -> i32 {
    ob::data_delete(node);
    0
}

/// EETechTreeNode::SetButton: a new button, swapped into the node's unit classes.
pub fn ee_gamecpp_tech_node_set_button(n: TechNodeId, button: u32) {
    for class in unit_classes(n) {
        let player = tree_player(ob::tree_of(n));
        let new = ob::button_get(button as i64);
        swap_button(player, class, ob::button(n) as u64, new as i64);
    }
    ob::set_button_id(n, button as i32);
}

/// EETechTreeNode::NeedsUnitMedia (`captured`: TNMT records the answer) and NeedsUnitMediaUncaptured: whether the
/// node makes a building or mine whose media this game needs (ee_tech tree.rs needs_unit_media).
pub fn ee_gamecpp_tech_needs_unit_media(n: TechNodeId, captured: bool) -> bool {
    // the node's class (none for an id 0 or less or an empty table entry) and its family
    let class_family = || {
        let unit_class = data_of(n).mUnitClass;
        let class = if unit_class > 0 { ob::class_at(unit_class as i64) } else { 0 };
        (unit_class, if class != 0 { Some(ob::class_family(class) as i32) } else { None })
    };
    let (_, family) = class_family();
    let f = node_record(n);
    let tree = ob::tree_of(n);
    let start = ob::with_tree(tree, |t| t.mStartEpoch);
    let result = ee_tech_needs_unit_media(
        family.is_some(),
        family.unwrap_or(-1),
        f.mScenEditorObsoleted,
        f.mObsoleteEpoch as i32,
        start as i32,
    );
    if captured {
        ee_tech_capture_walk_begin(); // TNMT (TEST ONLY: ee_sim tech nodes_capture.rs)
        let (unit_class, family) = class_family();
        let nf = ob::nf(n);
        let nd = store::data_fields(n);
        if let Some(tid) = ob::tree_id(tree) {
            store::with_tree(tid, |tf| {
                ee_tech_capture_node_walk(
                    10,
                    None,
                    -1,
                    Some(&nf),
                    nd.as_ref(),
                    Some(tf),
                    unit_class,
                    family.unwrap_or(-1),
                    result as i32,
                );
            });
        } else {
            ee_tech_capture_node_walk(
                10,
                None,
                -1,
                Some(&nf),
                nd.as_ref(),
                None,
                unit_class,
                family.unwrap_or(-1),
                result as i32,
            );
        }
    }
    result
}

/// EETechTreeEpoch::GetBuildTime: the epoch's research time (computer players need half of it); TNMT records it.
pub fn ee_gamecpp_tech_epoch_build_time(e: TechNodeId) -> i32 {
    // (TNWK, TEST ONLY: asked once, as the test did)
    let human = i64::from(crate::gamecpp::records::player_is_human(tree_player(ob::tree_of(e)) as usize)) as i32;
    let build_time = data_of(e).mBuildTime as i32;
    let result = ee_tech_epoch_build_time(human, build_time);
    ee_tech_capture_walk_begin(); // TNMT (TEST ONLY)
    ee_tech_capture_node_walk(6, None, -1, None, None, None, human, build_time, result);
    result as i32
}

/// The saved game's walks' context: the tree and the file.
struct TbSave {
    tree: P,
    file: P,
}

/// The saved game's walks' host: the file's long and bool (as EESavePrimitive reads and writes them), the rest the
/// tech host's.
fn tb_save_host(context: ee_sim::tech::nodes::TechCtx, op: i32, io: &mut EeTechHostIo) -> i32 {
    let c: &TbSave = crate::gamecpp::records::at_head_mut(context.as_ptr::<TbSave>() as usize, 0);
    if !(EE_TECH_HOST_READ_LONG..=EE_TECH_HOST_WRITE_BOOL).contains(&op) {
        return ee_gamecpp_tech_host(ee_sim::tech::nodes::TechCtx(c.tree), op, io);
    }
    let f = Pf(c.file);
    let result = match op {
        EE_TECH_HOST_READ_LONG => {
            let mut v = io.v[0] as i32;
            let r = f.read_long(&mut v);
            io.v[0] = v as i32;
            r
        }
        EE_TECH_HOST_READ_BOOL => {
            let mut v = io.v[0] != 0;
            let r = f.read_bool(&mut v);
            io.v[0] = v as i32;
            r
        }
        EE_TECH_HOST_WRITE_LONG => f.write_long(io.v[0] as i32),
        _ => f.write_bool(io.v[0] != 0),
    };
    result as i32
}

/// EETechTree::Load (`load`: the saved research, obsolete and editor-obsoleted ids, the epochs and each epoch's
/// state) and Save (the same written; the last epoch's write result) of a saved game (ee_tech tree_load, tree_save).
pub(crate) fn ee_gamecpp_tech_tree_save(
    tree: *mut c_void,
    file: *mut c_void,
    load: bool,
    major: u32,
    minor: u32,
) -> i32 {
    let mut context = TbSave { tree: tree as P, file: file as P };
    let op = if load { EeTechTreeOp::Load } else { EeTechTreeOp::Save };
    ee_tech_walk_tree(
        ee_sim::tech::nodes::TechCtx::from_ptr(core::ptr::from_mut(&mut context)),
        tb_save_host,
        op,
        ob::live_tree(tree as P),
        major as i32,
        minor as i32,
        std::ptr::null_mut(),
    ) as i32
}

/// A capture record (EESimCaptureRecord): the payload's bytes, committed whole.
#[derive(Default)]
pub(crate) struct TbRecord(pub(crate) Vec<u8>);

impl TbRecord {
    pub(crate) fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    pub(crate) fn commit(self, tag: &[u8; 4]) {
        ee_sim::app::capture::commit(u32::from_le_bytes(*tag), &self.0);
    }
}

thread_local! {
    /// SumCosts' depth: only the outermost call is recorded (the walk's own recursion is not a call of the game's).
    static TB_SUM_DEPTH: Cell<i32> = const { Cell::new(0) };
}

/// EETechTree::SumCosts: the resource costs of a tech and every unresearched prerequisite and upgrade path to it;
/// TSUM (TEST ONLY) records the outermost call: player, id, unit class, the seven costs before and after.
pub unsafe fn ee_gamecpp_tech_sum_costs_captured(tree: *mut c_void, id: i32, unit_class: i32, costs: *mut i32) {
    let costs = &mut *(costs as *mut [i32; 7]);
    if ee_sim::app::capture::ee_app_capture_active() && TB_SUM_DEPTH.get() == 0 {
        TB_SUM_DEPTH.set(TB_SUM_DEPTH.get() + 1);
        let mut r = TbRecord::default();
        r.i32(player_index(tree as P));
        r.i32(id);
        r.i32(unit_class);
        for &c in costs.iter() {
            r.i32(c);
        }
        ee_gamecpp_tech_sum_costs(tree, id, unit_class, costs);
        for &c in costs.iter() {
            r.i32(c);
        }
        r.commit(b"TSUM");
        TB_SUM_DEPTH.set(TB_SUM_DEPTH.get() - 1);
        return;
    }
    ee_gamecpp_tech_sum_costs(tree, id, unit_class, costs);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_appends_little_endian() {
        let mut r = TbRecord::default();
        r.i32(-1);
        r.u32(2);
        r.bytes(&[7]);
        assert_eq!(r.0, vec![0xff, 0xff, 0xff, 0xff, 2, 0, 0, 0, 7]);
    }

    #[test]
    fn the_tech_record_is_the_files() {
        assert_eq!(std::mem::size_of::<EeTechTreeRecord>(), 0x10c);
        assert_eq!((TB_FIRST_NODE_ID, TB_PREHISTORIC_AGE), (1000, 30145));
    }
}
