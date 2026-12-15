//! TEST ONLY: the tech tree's capture records written where its walks run (were the C++ wrappers of
//! EETechTreeNode.cpp, EETechTreeEpoch.cpp, EETechTree.cpp and EETechCapture.cpp's TNWK and TRTE records;
//! ee/EETechCapture.h has their layouts): TNRS (a node's or an epoch's research), TNPR (a node's prerequisite),
//! TSOL (an epoch's counter and availability), TTRS (the tree's research), TEPO (the epoch setters), TRTE
//! (ResearchToEpoch's steps) and TNWK / TNMT (a walk's steps). Each record is the C++'s byte for byte: the state
//! before, the body, the state after; without a capture each is the body alone.
//!
//! Both top-level tree mutations and nested research operations enter these
//! capture routines, preserving the order of records.

#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 elsewhere

use crate::ids::TechNodeId;

use crate::app::capture;
use crate::tech::capture_rec::{self, node_bytes, tag, tree_bytes, Bytes};
use crate::tech::nodes::{
    epoch_add_sol, epoch_research, epoch_update_availability, node_research, node_set_prerequisite, tree_research,
    EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields, TechHost, Tree,
};
use crate::tech::tree;

/// `EETechCaptureNode`: the node's state with its tree's.
fn node_state<H: TechHost + ?Sized>(h: &mut H, r: &mut Bytes, t: Tree, n: TechNodeId) {
    let count = h.epoch_count();
    h.read_store(|store, _| {
        let nf = store.fields(n);
        let df = store.node_data(n).map(|data| &data.fields);
        r.0.extend_from_slice(&node_bytes(nf, df, Some(store.tree_fields(t.0)), count).0);
    });
}

/// `EETechCaptureEpoch`: the node's state, then the epoch's counters.
fn epoch_state<H: TechHost + ?Sized>(h: &mut H, r: &mut Bytes, t: Tree, e: TechNodeId) {
    node_state(h, r, t, e);
    let f = h.node_fields(e);
    r.i32(f.mRequiredSOL as i64).i32(f.mCurrentSOL as i64).u32(f.mIsCountingSOL as u32);
}

/// `EETechCaptureTree`: the tree's state with its player index.
fn tree_state<H: TechHost + ?Sized>(h: &H, r: &mut Bytes, player: i32) {
    let b = h.tree_fields(|tf| tree_bytes(tf, player as i32));
    r.0.extend_from_slice(&b.0);
}

fn epoch_id<H: TechHost + ?Sized>(h: &mut H, n: TechNodeId) -> Option<i32> {
    let id = h.node_data(n).mID as i32;
    tree::is_epoch_id(id, h.epoch_count()).then_some(id)
}

/// The virtual `ResearchNode`: a node's (TNRS 0) or an epoch's, which researches its own id (TNRS 1).
pub fn research_node<H: TechHost + ?Sized>(h: &mut H, t: Tree, n: TechNodeId, unit: Option<crate::ids::UnitId>) -> i32 {
    if let Some(id) = epoch_id(h, n) {
        return research_epoch(h, t, n, id, unit);
    }
    let Some(owner) = h.active_recording() else {
        return node_research(h, n, unit);
    };
    let mut r = Bytes::default();
    r.u32(0).i32(h.player_index() as i64);
    node_state(h, &mut r, t, n);
    let result = node_research(h, n, unit);
    r.i32(result as i64);
    node_state(h, &mut r, t, n);
    owner.commit(tag(b"TNRS"), &r.0);
    result
}

/// `EETechTreeEpoch::Research(id, unit)` (TNRS 1).
pub fn research_epoch<H: TechHost + ?Sized>(
    h: &mut H,
    t: Tree,
    e: TechNodeId,
    id: i32,
    unit: Option<crate::ids::UnitId>,
) -> i32 {
    let Some(owner) = h.active_recording() else {
        return epoch_research(h, t, e, id, unit);
    };
    let mut r = Bytes::default();
    r.u32(1).i32(h.player_index() as i64).i32(id as i64);
    epoch_state(h, &mut r, t, e);
    let result = epoch_research(h, t, e, id, unit);
    r.i32(result as i64);
    epoch_state(h, &mut r, t, e);
    owner.commit(tag(b"TNRS"), &r.0);
    result
}

/// `EETechTreeNode::SetPrerequisite(id)` (TNPR).
pub fn set_prerequisite<H: TechHost + ?Sized>(h: &mut H, t: Tree, n: TechNodeId, id: i32) {
    let Some(owner) = h.active_recording() else {
        node_set_prerequisite(h, n, id);
        return;
    };
    let mut r = Bytes::default();
    r.i32(h.player_index() as i64);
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
    let Some(owner) = h.active_recording() else {
        body(h);
        return;
    };
    let mut r = Bytes::default();
    r.u32(kind).i32(h.player_index() as i64);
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

// The capture distinguishes the absence of a unit from a stale arena key.
fn research_unit(world: &crate::World, unit: Option<crate::ids::UnitId>) -> i32 {
    unit.map_or(-1, |id| world.units().get(id).map_or(0, |u| u.rts.mUnitID as i32))
}

/// `EETechTree::Research(id, unit)` (TTRS): the next epoch's counter before and after.
pub fn research<H: TechHost + ?Sized>(h: &mut H, t: Tree, id: i32, unit: Option<crate::ids::UnitId>) {
    let Some(owner) = h.active_recording() else {
        tree_research(h, t, id, unit);
        return;
    };
    // the next epoch as it was before the research (the C++ computed it once)
    let (next, unit_id) =
        h.read_store(|store, world| (store.tree_fields(t.0).mCurrentEpoch as i32 + 1, research_unit(world, unit)));
    let next_sol = |h: &mut H| {
        if next < h.epochs() {
            let epoch = h.epoch(next);
            h.node_fields(epoch).mCurrentSOL as i32
        } else {
            -1
        }
    };
    let player = h.player_index();
    let mut r = Bytes::default();
    r.i32(id as i64).i32(unit_id as i64);
    tree_state(h, &mut r, player);
    let before = next_sol(h);
    r.i32(before as i64);
    tree_research(h, t, id, unit);
    tree_state(h, &mut r, player);
    let after = next_sol(h);
    r.i32(after as i64);
    owner.commit(tag(b"TTRS"), &r.0);
}

/// TEPO: `SetEpoch` (`what` 0), `ResearchToEpoch` (1), `SetEpochRange` (2, with `end`), before their walk.
pub fn epochs_record<H: TechHost + ?Sized>(h: &mut H, _t: Tree, change: crate::tech::nodes::EpochChange) {
    let Some(owner) = h.active_recording() else {
        return;
    };
    let mut r = Bytes::default();
    use crate::tech::nodes::EpochChange;
    match change {
        EpochChange::Set(epoch) => {
            r.u32(0).i32(epoch as i64);
        }
        EpochChange::ResearchTo(epoch) => {
            r.u32(1).i32(epoch as i64);
        }
        EpochChange::Range { start, end } => {
            r.u32(2).i32(start as i64).i32(end as i64);
        }
    }
    let player = h.player_index();
    tree_state(h, &mut r, player);
    owner.commit(tag(b"TEPO"), &r.0);
}

/// TRTE: the record of the ResearchToEpoch whose steps were collected: their head, the tree, every epoch.
pub fn research_to_epoch_record<H: TechHost + ?Sized>(h: &mut H, t: Tree, epoch: i32, local: bool, steps: &[[i32; 2]]) {
    let Some(owner) = h.active_recording() else {
        return;
    };
    let epochs = h.epochs();
    let mut r = Bytes(capture_rec::research_to_epoch_bytes(epoch as i32, epochs as i32, local, steps));
    let player = h.player_index();
    tree_state(h, &mut r, player);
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

pub(super) struct Walk {
    pub kind: i32,
    pub with_tree: bool,
    pub node: Option<TechNodeId>,
    pub a: i32,
    pub b: i32,
    pub result: i32,
}

/// The host's TNWK walk record (`node` may be empty; the tree's state when `with_tree`).
pub(super) fn walk<H: TechHost + ?Sized>(h: &mut H, t: Tree, record: Walk, steps: &[[i32; 2]]) {
    let Some(owner) = h.active_recording() else {
        return;
    };
    let Walk { kind, a, b, result, with_tree, node } = record;
    let player = h.player_index();
    let count = h.epoch_count();
    h.read_store(|s, _| {
        let tf = s.tree_fields(t.0);
        let tree = with_tree.then_some(tf);
        let node = node.map(|id| (s.fields(id), s.node_data(id).map(|d| &d.fields), Some(tf)));
        walk_record(&owner, kind, player, count, tree, node, a, b, result, steps);
    });
}

/// TNMT has no steps or tree trailer. Record the same world and node that
/// supplied the result, even when there is no game host installed.
pub(super) fn node_walk(world: &crate::World, kind: i32, node: Option<TechNodeId>, a: i32, b: i32, result: i32) {
    if !world.shared.recording.active() {
        return;
    }
    let s = world.tech();
    let snapshot = node.map(|id| {
        let n = s.fields(id);
        (n, s.node_data(id).map(|d| &d.fields), n.mTree.map(|tree| s.tree_fields(tree)))
    });
    walk_record(&world.shared.recording, kind, -1, s.epochs.count, None, snapshot, a, b, result, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::nodes::tests::World;
    use crate::tech::nodes::TreeRecords;
    #[test]
    fn research_keeps_absent_live_and_stale_units_distinct() {
        let mut world = crate::World::new();
        let mut unit = crate::world::Unit::new(true);
        unit.rts.mUnitID = 51;
        let (id, _) = world.units_mut().insert(Box::new(unit), true);
        assert_eq!(research_unit(&world, None), -1);
        assert_eq!(research_unit(&world, Some(id)), 51);
        world.units_mut().remove(id);
        let mut next = crate::world::Unit::new(true);
        next.rts.mUnitID = 52;
        let (next_id, _) = world.units_mut().insert(Box::new(next), true);
        assert_eq!(research_unit(&world, Some(id)), 0);
        assert_eq!(research_unit(&world, Some(next_id)), 52);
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
        let mut h = World::new(&[]);
        assert_eq!(research_node(&mut h, t, n, None), tree::RESULT_RESEARCHED);
        assert!(h.node_fields(n).mIsResearched);
        assert!(!h.log.iter().any(|op| op == "player index"));
        epochs_record(&mut h, t, crate::tech::nodes::EpochChange::Range { start: 1, end: 4 });
        research_to_epoch_record(&mut h, t, 1, false, &[]);
        assert!(!h.log.iter().any(|op| op == "player index"));
    }

    #[test]
    fn epoch_ids_research_as_epochs() {
        let node = crate::tech::nodes::node_fields_new();
        let mut h = World::new(&[]);
        let data = EeTechNodeDataFields { mID: 1, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        assert!(epoch_id(&mut h, n).is_some());
        let data = EeTechNodeDataFields { mID: 1001, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        assert!(epoch_id(&mut h, n).is_none());
    }
}
