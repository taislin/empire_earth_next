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

use ee_sim::tech::capture_rec::ee_tech_capture_walk_begin;
use ee_sim::tech::ffi::{ee_tech_epoch_build_time, ee_tech_needs_unit_media};
use ee_sim::tech::nodes::{
    assign as ee_tech_node_assign, ee_tech_walk_tree, fill_from_record, EeTechHostIo, EeTechNodeDataFields,
    EeTechNodeFields, EeTechTreeOp, EeTechTreeRecord, EE_TECH_HOST_READ_BOOL, EE_TECH_HOST_READ_LONG,
    EE_TECH_HOST_WRITE_BOOL, EE_TECH_HOST_WRITE_LONG,
};
use ee_sim::tech::nodes_capture::ee_tech_capture_node_walk;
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
    ob::tf(tree).mPlayerIndex
}

/// The tree's player pointer (`mPlayer`; 0 when none is set).
pub(crate) fn player_pointer(tree: P) -> P {
    ob::tf(tree).mPlayer as P
}

pub(crate) use super::objects::{node_data, node_fields, tree_fields};

pub(crate) fn data_of(node: P) -> EeTechNodeDataFields {
    *ob::nd(node)
}

pub(crate) fn node_record(node: P) -> EeTechNodeFields {
    *ob::nf(node)
}

/// The node's unit classes (its data's class table's; none without data).
fn unit_classes(node: P) -> Vec<u32> {
    if node_data(node).is_null() {
        Vec::new()
    } else {
        ob::nd(node).unit_classes().to_vec()
    }
}

/// The record and the unit classes of a node or an epoch, after `mData` is made: the record read, the unit class
/// count (its status the result) and each class read, the record's fields filled in.
fn read_record(node: P, file: P, epoch: bool) -> (EeTechTreeRecord, i64) {
    // SAFETY: a plain record of integers, floats and bytes, all zero before the read
    let mut record: EeTechTreeRecord = unsafe { std::mem::zeroed() };
    let f = Pf(file);
    f.read_chars(&mut record as *mut EeTechTreeRecord as *mut u8, std::mem::size_of::<EeTechTreeRecord>() as u32);
    let mut count: u32 = 0;
    let result = f.read_ulong(&mut count);
    // each class read in place (its read's result ignored, as the original's)
    let mut classes: Vec<u32> = vec![0; count as usize];
    for class in classes.iter_mut() {
        f.read_ulong(class);
    }
    ob::nd_mut(node).class_table_mut().classes = classes;
    fill_from_record(ob::nf(node), ob::nd_mut(node), &record, epoch);
    (record, result)
}

/// EETechTreeNode::Load: the node's record from the tech tree file, a cost table per unit class scaled by its
/// factor, its epoch and its button.
pub fn ee_gamecpp_tech_node_load(node: *mut c_void, file: *mut c_void, tree: *mut c_void) -> i32 {
    let node = node as P;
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
        let costs = &mut ob::nd_mut(node).class_table_mut().costs;
        if !costs.iter().any(|&(key, _)| key == class as i32) {
            costs.push((class as i32, table));
        }
    }
    // a node's epoch: set by its epoch's Load (the block holding it)
    let epoch = ee_tech_epoch_of(data.mID as i32) as i32;
    ob::nf(node).mEpoch = epoch;
    ob::set_button_id(node, record.mButton as i32);
    result as i32
}

/// EETechTreeEpoch::Load: the epoch's record and its tech nodes from the tech tree file (nodes with epoch ids are
/// dropped).
pub fn ee_gamecpp_tech_epoch_load(epoch: *mut c_void, file: *mut c_void, tree: *mut c_void) -> i32 {
    let epoch = epoch as P;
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
            result =
                ee_gamecpp_tech_node_load(node as *mut c_void, file as *mut c_void, ob::tree_of(epoch) as *mut c_void)
                    as i64;
            let id = data_of(node).mID;
            if result == TB_OK && id >= TB_FIRST_NODE_ID {
                // the node belongs to the epoch whose block holds it (the original: id / 1000 - 1)
                ob::nf(node).mEpoch = data.mID;
                ee_tech_register_node(id as i32, data.mID as i32);
                epoch_insert(epoch, node);
            } else {
                ee_gamecpp_tech_node_unload(node as *mut c_void);
                ob::node_delete(node);
            }
        }
    }
    result as i32
}

/// EETechTreeNode::operator=: another node's state, its data (with its class cost tables) shared.
pub fn ee_gamecpp_tech_node_assign(node: *mut c_void, other: *const c_void) -> *mut c_void {
    let (n, o) = (node as P, other as P);
    if n != o {
        // the record's fields: ee_tech nodes.rs assign (the original's copy of mData->mMakesUnit onto the same
        // shared data was a self-assignment, dropped); the shared block already holds the class cost tables
        ob::share(n, o);
        ee_tech_node_assign(ob::nf(n), ob::nf(o), false);
    }
    node
}

/// EETechTreeEpoch::operator=: another epoch's state, its nodes deep-copied for this epoch's tree (the node data
/// stays shared).
pub fn ee_gamecpp_tech_epoch_assign(epoch: *mut c_void, other: *const c_void) -> *mut c_void {
    let (e, o) = (epoch as P, other as P);
    ob::share(e, o);
    if e != o {
        ee_tech_node_assign(ob::nf(e), ob::nf(o), true);
    }
    ee_gamecpp_tech_epoch_delete_nodes(epoch, false);
    for node in epoch_nodes(o) {
        let copy = ob::node_new();
        ee_gamecpp_tech_node_assign(copy as *mut c_void, node as *const c_void);
        ob::set_tree(copy, ob::tree_of(e));
        epoch_insert(e, copy);
    }
    epoch
}

/// The EETechTree constructor's body: every epoch, the prehistoric one current, the end the last.
pub fn ee_gamecpp_tech_tree_init(tree: *mut c_void) {
    let tree = tree as P;
    {
        let t = ob::tf(tree);
        t.mCurrentEpoch = 0;
        t.mStartEpoch = 0;
        t.mEndEpoch = ee_tech_epoch_count() as i32 - 1;
        t.mMediaID = 0;
        t.mEpochNameID = TB_PREHISTORIC_AGE;
        t.mIsLoaded = false;
        t.mSaved = None;
        t.mEpochsBeforeWonders = 1;
        t.mPlayerIndex = 0;
        t.mPlayer = std::ptr::null_mut();
        t.mEpochs = None;
    }
    ob::epochs_resize(tree, ee_tech_epoch_count() as i64);
}

/// EETechTree::operator=: another tree's epochs (deep copies), epoch range and player; the copy is not loaded.
pub(crate) fn ee_gamecpp_tech_tree_assign(tree: *mut c_void, other: *const c_void) -> *mut c_void {
    let (t, o) = (tree as P, other as P);
    {
        let (cur, start, end, idx, pl) = {
            let of = ob::tf(o);
            (of.mCurrentEpoch, of.mStartEpoch, of.mEndEpoch, of.mPlayerIndex, of.mPlayer)
        };
        let tf = ob::tf(t);
        tf.mCurrentEpoch = cur;
        tf.mStartEpoch = start;
        tf.mEndEpoch = end;
        tf.mPlayerIndex = idx;
        tf.mPlayer = pl;
    }
    let count = ob::epoch_count(o);
    ob::epochs_resize(t, count);
    for i in 0..count {
        let epoch = ob::epoch_at(t, i);
        ob::set_tree(epoch, t);
        ee_gamecpp_tech_epoch_assign(epoch as *mut c_void, ob::epoch_at(o, i) as *const c_void);
    }
    ob::tf(t).mIsLoaded = false;
    tree
}

/// EETechTree::SetPlayer: the tree's player and, for a player, its index.
pub(crate) fn ee_gamecpp_tech_set_player(tree: *mut c_void, player: *mut c_void) {
    ob::tf(tree as P).mPlayer = player.cast();
    if !player.is_null() {
        let index = ob::player_id(player as P) as i32;
        ob::tf(tree as P).mPlayerIndex = index;
    }
}

/// The node's destructor (`destroy`: its unit media unloaded when loaded and its unit classes given their default
/// buttons back) and ClearClassCosts (the class cost tables freed).
pub fn ee_gamecpp_tech_node_free(node: *mut c_void, destroy: bool) {
    let n = node as P;
    if destroy {
        let tree = ob::tree_of(n);
        if node_record(n).mIsUnitMediaLoaded {
            let player = tree_player(tree);
            if player != 0 {
                h(O::PlUnloadClassMedia, player, &[data_of(n).mUnitClass as i64]);
            }
        }
        if !node_data(n).is_null() {
            for class in unit_classes(n) {
                let player = tree_player(tree);
                if player != 0 {
                    swap_button(player, class, ob::button(n) as u64, 0);
                }
            }
        }
    }
    if node_data(n).is_null() {
        return;
    }
    ob::nd_mut(n).class_table_mut().costs.clear();
}

/// Player `player`'s swap of unit class `class`'s button `old` for `new` (0: none; the player's
/// `EE_UNITS_PLAYER_DO_SWAP_BUTTONS`).
fn swap_button(player: P, class: u32, old: u64, new: i64) {
    use ee_sim::units::player_body::{game::ee_units_player_body, EE_UNITS_PLAYER_DO_SWAP_BUTTONS};
    // SAFETY: the node's tree's live player and its class's buttons
    ee_units_player_body(player as *mut c_void, EE_UNITS_PLAYER_DO_SWAP_BUTTONS, old, class as i64, new, 0.0);
}

/// EETechTreeNode::Unload: the node's data deleted; 0.
pub fn ee_gamecpp_tech_node_unload(node: *mut c_void) -> i32 {
    if !node_data(node as P).is_null() {
        ob::data_delete(node as P);
    }
    0
}

/// EETechTreeNode::SetButton: a new button, swapped into the node's unit classes.
pub fn ee_gamecpp_tech_node_set_button(node: *mut c_void, button: u32) {
    let n = node as P;
    for class in unit_classes(n) {
        let player = tree_player(ob::tree_of(n));
        let new = ob::button_get(button as i64);
        swap_button(player, class, ob::button(n) as u64, new as i64);
    }
    ob::set_button_id(n, button as i32);
}

/// EETechTreeNode::NeedsUnitMedia (`captured`: TNMT records the answer) and NeedsUnitMediaUncaptured: whether the
/// node makes a building or mine whose media this game needs (ee_tech tree.rs needs_unit_media).
pub fn ee_gamecpp_tech_needs_unit_media(node: *mut c_void, captured: bool) -> bool {
    let n = node as P;
    // the node's class (none for an id 0 or less or an empty table entry) and its family
    let class_family = || {
        let unit_class = data_of(n).mUnitClass;
        let class = if unit_class > 0 { ob::class_at(unit_class as i64) } else { 0 };
        (unit_class, if class != 0 { Some(ob::class_family(class) as i32) } else { None })
    };
    let (_, family) = class_family();
    let f = node_record(n);
    let tree = ob::tree_of(n);
    let start = ob::tf(tree).mStartEpoch;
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
        let nf = (n != 0).then(|| &*ob::nf(n));
        let nd = (!node_data(n).is_null()).then(|| ob::nd(n));
        let tf = (tree != 0).then(|| &*ob::tf(tree));
        ee_tech_capture_node_walk(10, None, -1, nf, nd, tf, unit_class, family.unwrap_or(-1), result as i32);
    }
    result
}

/// EETechTreeEpoch::GetBuildTime: the epoch's research time (computer players need half of it); TNMT records it.
pub fn ee_gamecpp_tech_epoch_build_time(epoch: *mut c_void) -> i32 {
    let e = epoch as P;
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
unsafe extern "C" fn tb_save_host(context: *mut c_void, op: i32, io: *mut EeTechHostIo) -> i32 {
    // SAFETY: the context ee_gamecpp_tech_tree_save passed, alive for the walk
    let c = unsafe { &*(context as *const TbSave) };
    if !(EE_TECH_HOST_READ_LONG..=EE_TECH_HOST_WRITE_BOOL).contains(&op) {
        // SAFETY: the walk's io
        return unsafe { ee_gamecpp_tech_host(c.tree as *mut c_void, op, io as *mut _) };
    }
    // SAFETY: the walk's io
    let io = unsafe { &mut *io };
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
    // SAFETY: the context outlives the walk; the tree's record is live
    {
        ee_tech_walk_tree(
            core::ptr::from_mut(&mut context).cast(),
            tb_save_host,
            op,
            tree_fields(tree as P),
            major as i32,
            minor as i32,
            std::ptr::null_mut(),
        ) as i32
    }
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
    // SAFETY: the caller's seven costs
    let costs = unsafe { &mut *(costs as *mut [i32; 7]) };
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
