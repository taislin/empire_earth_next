//! TEST ONLY: the tech tree's capture records written where its walks run (were the C++ wrappers of
//! EETechTreeNode.cpp, EETechTreeEpoch.cpp, EETechTree.cpp and EETechCapture.cpp's TNWK and TRTE records;
//! ee/EETechCapture.h has their layouts): TNRS (a node's or an epoch's research), TNPR (a node's prerequisite),
//! TSOL (an epoch's counter and availability), TTRS (the tree's research), TEPO (the epoch setters), TRTE
//! (ResearchToEpoch's steps) and TNWK / TNMT (a walk's steps). Each record is the C++'s byte for byte: the state
//! before, the body, the state after; without a capture each is the body alone.
//!
//! The entry points the game calls (ee_tech_walk_node, _epoch, _tree) and the walks' own calls of those entry points
//! (the host operations the C++ answered through its wrappers) both come here, so the records keep their order.

#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 elsewhere

use crate::ids::TechNodeId;
use std::ffi::c_void;

use crate::app::capture;
use crate::tech::capture_rec::{self, node_bytes, tag, tree_bytes, Bytes};
use crate::tech::nodes::{
    data as read_data, epoch_add_sol, epoch_research, epoch_update_availability, node_research, node_set_prerequisite,
    rd as read_node, tree_research, EeTechHostIo, EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields, TechHost,
    Tree,
};
use crate::tech::tree;

/// The tree's player index (`mPlayerIndex`) -> `v[0]`
pub const EE_TECH_HOST_PLAYER_INDEX: i32 = 7;
/// The researching unit's id (`unit`, an `EEComplexUnit*`; -1 without one) -> `v[0]`
pub const EE_TECH_HOST_UNIT_ID: i32 = 8;

fn player_index<H: TechHost + ?Sized>(h: &mut H) -> i32 {
    h.value(EE_TECH_HOST_PLAYER_INDEX, -1)
}

/// `EETechCaptureNode`: the node's state with its tree's.
fn node_state<H: TechHost + ?Sized>(h: &mut H, r: &mut Bytes, t: Tree, n: TechNodeId) {
    let count = h.epoch_count();
    let nf = read_node(n);
    let df = crate::tech::store::data_fields(n);
    let b = t.with_ref(|tf| node_bytes(&nf, df.as_ref(), Some(tf), count as i32));
    r.0.extend_from_slice(&b.0);
}

/// `EETechCaptureEpoch`: the node's state, then the epoch's counters.
fn epoch_state<H: TechHost + ?Sized>(h: &mut H, r: &mut Bytes, t: Tree, e: TechNodeId) {
    node_state(h, r, t, e);
    let f = read_node(e);
    r.i32(f.mRequiredSOL as i64).i32(f.mCurrentSOL as i64).u32(f.mIsCountingSOL as u32);
}

/// `EETechCaptureTree`: the tree's state with its player index.
fn tree_state(r: &mut Bytes, t: Tree, player: i32) {
    let b = t.with_ref(|tf| tree_bytes(tf, player as i32));
    r.0.extend_from_slice(&b.0);
}

fn epoch_id<H: TechHost + ?Sized>(h: &mut H, n: TechNodeId) -> Option<i32> {
    let id = read_data(n).mID as i32;
    tree::is_epoch_id(id, h.epoch_count()).then_some(id)
}

/// The virtual `ResearchNode`: a node's (TNRS 0) or an epoch's, which researches its own id (TNRS 1).
pub fn research_node<H: TechHost + ?Sized>(h: &mut H, t: Tree, n: TechNodeId, unit: *mut c_void) -> i32 {
    if let Some(id) = epoch_id(h, n) {
        return research_epoch(h, t, n, id, unit);
    }
    let Some(owner) = capture::active_recording() else {
        return node_research(h, n, unit);
    };
    let mut r = Bytes::default();
    r.u32(0).i32(player_index(h) as i64);
    node_state(h, &mut r, t, n);
    let result = node_research(h, n, unit);
    r.i32(result as i64);
    node_state(h, &mut r, t, n);
    owner.commit(tag(b"TNRS"), &r.0);
    result
}

/// `EETechTreeEpoch::Research(id, unit)` (TNRS 1).
pub fn research_epoch<H: TechHost + ?Sized>(h: &mut H, t: Tree, e: TechNodeId, id: i32, unit: *mut c_void) -> i32 {
    let Some(owner) = capture::active_recording() else {
        return epoch_research(h, t, e, id, unit);
    };
    let mut r = Bytes::default();
    r.u32(1).i32(player_index(h) as i64).i32(id as i64);
    epoch_state(h, &mut r, t, e);
    let result = epoch_research(h, t, e, id, unit);
    r.i32(result as i64);
    epoch_state(h, &mut r, t, e);
    owner.commit(tag(b"TNRS"), &r.0);
    result
}

/// `EETechTreeNode::SetPrerequisite(id)` (TNPR).
pub fn set_prerequisite<H: TechHost + ?Sized>(h: &mut H, t: Tree, n: TechNodeId, id: i32) {
    let Some(owner) = capture::active_recording() else {
        node_set_prerequisite(h, n, id);
        return;
    };
    let mut r = Bytes::default();
    r.i32(player_index(h) as i64);
    node_state(h, &mut r, t, n);
    r.i32(id as i64);
    node_set_prerequisite(h, n, id);
    node_state(h, &mut r, t, n);
    owner.commit(tag(b"TNPR"), &r.0);
}

fn counter_step<H: TechHost + ?Sized>(h: &mut H, t: Tree, e: TechNodeId, kind: u32) {
    let body = |h: &mut H| {
        if kind == 0 {
            epoch_add_sol(h, t, e)
        } else {
            epoch_update_availability(h, t, e)
        }
    };
    let Some(owner) = capture::active_recording() else {
        body(h);
        return;
    };
    let mut r = Bytes::default();
    r.u32(kind).i32(player_index(h) as i64);
    epoch_state(h, &mut r, t, e);
    body(h);
    epoch_state(h, &mut r, t, e);
    owner.commit(tag(b"TSOL"), &r.0);
}

/// `EETechTreeEpoch::AddSOL` (TSOL 0).
pub fn add_sol<H: TechHost + ?Sized>(h: &mut H, t: Tree, e: TechNodeId) {
    counter_step(h, t, e, 0);
}

/// `EETechTreeEpoch::UpdateAvailability` (TSOL 1).
pub fn update_availability<H: TechHost + ?Sized>(h: &mut H, t: Tree, e: TechNodeId) {
    counter_step(h, t, e, 1);
}

/// `EETechTree::Research(id, unit)` (TTRS): the next epoch's counter before and after.
pub fn research<H: TechHost + ?Sized>(h: &mut H, t: Tree, id: i32, unit: *mut c_void) {
    let Some(owner) = capture::active_recording() else {
        tree_research(h, t, id, unit);
        return;
    };
    // the next epoch as it was before the research (the C++ computed it once)
    let next = t.with_ref(|tf| tf.mCurrentEpoch as i32) + 1;
    let next_sol = |h: &mut H| {
        if next < h.epochs() {
            read_node(h.epoch(next)).mCurrentSOL as i32
        } else {
            -1
        }
    };
    let mut io = EeTechHostIo { unit, ..Default::default() };
    io.v[0] = -1;
    h.call(EE_TECH_HOST_UNIT_ID, &mut io);
    let player = player_index(h);
    let mut r = Bytes::default();
    r.i32(id as i64).i32(io.v[0] as i64);
    tree_state(&mut r, t, player);
    let before = next_sol(h);
    r.i32(before as i64);
    tree_research(h, t, id, unit);
    tree_state(&mut r, t, player);
    let after = next_sol(h);
    r.i32(after as i64);
    owner.commit(tag(b"TTRS"), &r.0);
}

/// TEPO: `SetEpoch` (`what` 0), `ResearchToEpoch` (1), `SetEpochRange` (2, with `end`), before their walk.
pub fn epochs_record<H: TechHost + ?Sized>(h: &mut H, t: Tree, what: i32, epoch: i32, end: i32) {
    let Some(owner) = capture::active_recording() else {
        return;
    };
    let mut r = Bytes::default();
    r.u32(what as u32).i32(epoch as i64);
    if what == 2 {
        r.i32(end as i64);
    }
    tree_state(&mut r, t, player_index(h));
    owner.commit(tag(b"TEPO"), &r.0);
}

/// TRTE: the record of the ResearchToEpoch whose steps were collected: their head, the tree, every epoch.
pub fn research_to_epoch_record<H: TechHost + ?Sized>(h: &mut H, t: Tree, epoch: i32, local: bool, steps: &[[i32; 2]]) {
    let Some(owner) = capture::active_recording() else {
        return;
    };
    let epochs = h.epochs();
    let mut r = Bytes(capture_rec::research_to_epoch_bytes(epoch as i32, epochs as i32, local, steps));
    tree_state(&mut r, t, player_index(h));
    for i in 0..epochs {
        let e = h.epoch(i);
        epoch_state(h, &mut r, t, e);
    }
    owner.commit(tag(b"TRTE"), &r.0);
}

/// TNWK / TNMT: the walk's record (its head with the steps taken off, the node's state, the tree's).
#[allow(clippy::too_many_arguments)]
fn walk_record(
    owner: &capture::Recording,
    kind: i32,
    player: i32,
    epoch_count: i32,
    tree: Option<&EeTechTreeFields>,
    node: Option<(&EeTechNodeFields, Option<&EeTechNodeDataFields>, Option<&EeTechTreeFields>)>,
    a: i32,
    b: i32,
    result: i32,
    steps: &[[i32; 2]],
) {
    let mut r = Bytes(capture_rec::capture_walk(
        kind as i32,
        if tree.is_some() { player as i32 } else { -1 },
        a as i32,
        b as i32,
        result as i32,
        steps,
    ));
    if let Some((n, d, nt)) = node {
        r.0.extend_from_slice(&node_bytes(n, d, nt, epoch_count as i32).0);
    }
    if let Some(t) = tree {
        r.0.extend_from_slice(&tree_bytes(t, player as i32).0);
    }
    owner.commit(capture_rec::ee_tech_capture_walk_tag(kind as i32), &r.0);
}

/// The host's TNWK walk record (`node` may be empty; the tree's state when `with_tree`).
pub fn walk<H: TechHost + ?Sized>(h: &mut H, t: Tree, io: &EeTechHostIo, steps: &[[i32; 2]]) {
    let Some(owner) = capture::active_recording() else {
        return;
    };
    let [kind, a, b, result, with_tree] = io.v;
    let player = player_index(h);
    let count = h.epoch_count();
    let node_snap = io.node.map(|n| (read_node(n), crate::tech::store::data_fields(n)));
    t.with_ref(|tf| {
        let tree = (with_tree != 0).then_some(tf);
        let node = node_snap.as_ref().map(|(nf, df)| (nf, df.as_ref(), Some(tf)));
        walk_record(&owner, kind, player, count, tree, node, a, b, result, steps);
    });
}

/// TNMT records have no steps or tree trailer. A media query includes the
/// node's tree state, read alongside its epoch count under one borrow.
pub fn ee_tech_capture_node_walk(
    kind: i32,
    node: Option<&EeTechNodeFields>,
    data: Option<&EeTechNodeDataFields>,
    node_tree: Option<crate::ids::TechTreeId>,
    a: i32,
    b: i32,
    result: i32,
) {
    let Some(owner) = capture::active_recording() else {
        return;
    };
    if let Some(node) = node {
        crate::tech::store::with(|s| {
            let tree = node_tree.map(|t| s.tree_fields(t));
            walk_record(&owner, kind, -1, s.epochs.count, None, Some((node, data, tree)), a, b, result, &[]);
        });
    } else {
        walk_record(&owner, kind, -1, 0, None, None, a, b, result, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::nodes::EE_TECH_HOST_EPOCH_COUNT;

    struct Host {
        log: Vec<i32>,
    }

    impl TechHost for Host {
        fn call(&mut self, op: i32, io: &mut EeTechHostIo) -> i32 {
            self.log.push(op);
            match op {
                EE_TECH_HOST_EPOCH_COUNT => io.v[0] = 3,
                EE_TECH_HOST_PLAYER_INDEX => io.v[0] = 2,
                _ => {}
            }
            0
        }
    }

    // without a capture (tests never set EE_SIM_CAPTURE) each wrapper is its body alone
    #[test]
    fn uncaptured_is_the_body() {
        let mut node = crate::tech::nodes::node_fields_new();
        node.mIsAvailable = true;
        let data = EeTechNodeDataFields { mID: 1000, mKind: 3, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        let tree_id = crate::tech::store::new_tree();
        let t = Tree(tree_id);
        let mut h = Host { log: Vec::new() };
        assert_eq!(research_node(&mut h, t, n, std::ptr::null_mut()), tree::RESULT_RESEARCHED);
        assert!(read_node(n).mIsResearched);
        assert!(!h.log.contains(&EE_TECH_HOST_PLAYER_INDEX));
        epochs_record(&mut h, t, 2, 1, 4);
        research_to_epoch_record(&mut h, t, 1, false, &[]);
        assert!(!h.log.contains(&EE_TECH_HOST_PLAYER_INDEX));
    }

    #[test]
    fn epoch_ids_research_as_epochs() {
        let node = crate::tech::nodes::node_fields_new();
        let mut h = Host { log: Vec::new() };
        let data = EeTechNodeDataFields { mID: 1, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        assert!(epoch_id(&mut h, n).is_some());
        let data = EeTechNodeDataFields { mID: 1001, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        assert!(epoch_id(&mut h, n).is_none());
    }
}
