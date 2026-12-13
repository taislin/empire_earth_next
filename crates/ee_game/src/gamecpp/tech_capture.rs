//! TEST ONLY: the tech tree's sweep record (TSWP) in Rust (game core lane, round 10; was EETechCapture.cpp's
//! EETechCaptureSweepImpl, NodeIndexesSafe and SumCostsSafe): every five game minutes, per player its tree's state
//! and checksum, and per node its availability, obsolescence, costs at three scales, SumCosts and its prerequisite
//! closure (DependsOn over every id). Reads the world, writes nothing to it. The node's and tree's bytes are ee_sim
//! tech's (capture_rec.rs); each C++ call is a case of EETechTreeEpoch.cpp's `EECore10OpB7` or of round 9's tech host.
//! Also the tree's, the upgrade's and the player's records of the civilization capture (screens civ_capture.rs).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::collections::BTreeSet;

use ee_base::error::checksum::EeErrorChecksum;
use ee_sim::tech::capture_rec::{capture_node, capture_tree};
use ee_sim::tech::tech_ids::ee_tech_epoch_count;

use super::P;
use crate::tech_tree::load::{data_of, TbRecord};
use crate::tech_tree::objects as ob;
use ee_sim::ids::TechNodeId;
use ee_sim::tech::nodes::{EeTechNodeOp, EeTechTreeOp};

/// `kTechEpochPrehistoric`, `kTechNone` (static_assert'd in EETechTreeEpoch.cpp): SumCosts walks the ids between.
const TC_FIRST_ID: i32 = 0;
const TC_NONE: i32 = 100000;

/// The tree's bytes (EETechCaptureTree): its player index and epochs.
fn tree_bytes(r: &mut TbRecord, tree: P) {
    let player_index = crate::tech_tree::load::player_index(tree);
    let bytes = ob::with_tree(tree, |tf| capture_tree(tf, player_index));
    r.bytes(&bytes);
}

/// The node's bytes (EETechCaptureNode): its state and its tree's epochs.
fn node_bytes(r: &mut TbRecord, node: TechNodeId) {
    let tree = ob::tree_of(node);
    let nd = ee_sim::tech::store::data_fields(node);
    let nf = ob::nf(node);
    let epochs = ee_tech_epoch_count() as i32;
    let bytes = if let Some(tid) = ob::tree_id(tree) {
        ee_sim::tech::store::with_tree(tid, |tf| capture_node(&nf, nd.as_ref(), Some(tf), epochs))
    } else {
        capture_node(&nf, nd.as_ref(), None, epochs)
    };
    r.bytes(&bytes);
}

/// Whether GetCost and SumCosts index gUnitClassTable and the upgrades in range for the node (the sweep calls them on
/// every node; the game only on the ones it offers).
fn node_indexes_safe(node: TechNodeId, count: usize) -> bool {
    let count = count as u32;
    if ob::unit_class(node, 0) as i64 as u32 >= count {
        return false;
    }
    let d = data_of(node);
    !d.mMakesUnit || (d.mUnitClass as u32) < count
}

/// Whether SumCosts can walk from the id without meeting a missing node (it dereferences every id in 0..99999).
fn sum_costs_safe(tree: P, id: i32, visiting: &mut BTreeSet<i32>, classes: &[Option<i32>]) -> bool {
    if !(TC_FIRST_ID..TC_NONE).contains(&id) {
        return true;
    }
    let Some(node) = ob::get(tree, id as i32) else {
        return false;
    };
    if visiting.contains(&id) {
        return true;
    }
    if !node_indexes_safe(node, classes.len()) {
        return false;
    }
    visiting.insert(id);
    let d = data_of(node);
    let mut safe = sum_costs_safe(tree, d.mPrerequisite1, visiting, classes)
        && sum_costs_safe(tree, d.mPrerequisite2, visiting, classes)
        && sum_costs_safe(tree, d.mPrerequisite3, visiting, classes)
        && sum_costs_safe(tree, d.mPrerequisite4, visiting, classes);
    let class_index = ob::unit_class(node, 0) as i64;
    if safe {
        if let Some(Some(tech)) = classes.get(class_index as usize) {
            safe = sum_costs_safe(tree, *tech, visiting, classes);
        }
    }
    visiting.remove(&id);
    safe
}

// Preserve holes in the class table. Only the prerequisite codes need to
// survive across the sweep's tech callbacks.
fn class_technologies(world: &ee_sim::World) -> Vec<Option<i32>> {
    let mut classes = vec![None; world.class_count()];
    for (id, class) in world.classes() {
        classes[id.index()] = Some(class.fields.mTechnology as i32);
    }
    classes
}

/// TSWP (EETechCaptureSweep): per player (1 on) its tree's head record, then one record per node and epoch.
pub fn ee_gamecpp_tech_capture_sweep() {
    let players = crate::gamecpp::records::PlayerRoster::capture();
    let classes = crate::sim_world::with_world(class_technologies);
    for p in 1..players.count {
        let player = players.at(p as i64);
        if player == 0 || ob::player_tree(player) == 0 {
            continue;
        }
        let tree = ob::player_tree(player);
        let ids = {
            let mut ids = crate::tech_tree::host::node_ids(tree);
            for e in 0..ob::epoch_count(tree) {
                ids.push(data_of(ob::epoch_at(tree, e)).mID);
            }
            ids
        };
        let mut head = TbRecord::default();
        head.u32(0);
        tree_bytes(&mut head, tree);
        head.u32(ids.len() as u32);
        let mut checksum = EeErrorChecksum::new(true);
        checksum.add(b"EETechTree", ob::tree_walk(tree, EeTechTreeOp::Checksum, 0, 0) as u32);
        head.u32(checksum.total());
        head.commit(b"TSWP");
        for &id in ids.iter() {
            let Some(node) = ob::get(tree, id as i32) else {
                continue;
            };
            let mut r = TbRecord::default();
            r.u32(1);
            r.i32(p as i32);
            node_bytes(&mut r, node);
            r.u32(ob::is_available(node) as u32);
            r.u32(ob::ee_gamecpp_tech_obj_obsolete(node) as u32);
            let class = ob::unit_class(node, 0) as i64;
            r.i32(class as i32);
            let safe = node_indexes_safe(node, classes.len());
            r.u32(safe as u32);
            if safe {
                for resource in 0..7i64 {
                    for scale in [1.0f32, 0.75, 1.5] {
                        r.i32(ob::ee_gamecpp_tech_obj_cost(node, resource as i32, class as i32, scale));
                    }
                }
            }
            let mut visiting = BTreeSet::new();
            if sum_costs_safe(tree, id, &mut visiting, &classes) {
                let mut costs: [i32; 7] = [0; 7];
                crate::tech_tree::load::ee_gamecpp_tech_sum_costs_captured(
                    tree as *mut _,
                    id,
                    class as i32,
                    &mut costs,
                );
                r.u32(1);
                for c in costs {
                    r.i32(c as i32);
                }
            } else {
                r.u32(0);
            }
            // the prerequisite closure, one bit per id of the list
            let mut bits: u32 = 0;
            for (j, &other) in ids.iter().enumerate() {
                if ob::walk(node, EeTechNodeOp::DependsOn, other as i32, false, 0) != 0 {
                    bits |= 1u32 << (j % 32);
                }
                if j % 32 == 31 || j + 1 == ids.len() {
                    r.u32(bits);
                    bits = 0;
                }
            }
            r.commit(b"TSWP");
        }
    }
}

/// The player's tree's part of the civilization capture's CVAP (nothing without a tree): the tree's record, then its
/// node ids (GetNodeIDs) and each node's flags (researched, obsolete, available, allowed, 16 for a node; 0 for none).
pub(crate) fn tree_nodes_record(player: P) -> Vec<u8> {
    let mut r = TbRecord::default();
    let tree = ob::player_tree(player);
    if tree == 0 {
        return r.0;
    }
    tree_bytes(&mut r, tree);
    let ids = crate::tech_tree::host::node_ids(tree);
    r.u32(ids.len() as u32);
    for id in ids {
        r.i32(id as i32);
        let Some(node) = ob::get(tree, id as i32) else {
            r.u32(0);
            continue;
        };
        let f = ob::nf(node);
        r.u32(
            f.mIsResearched as u32
                | (f.mIsObsolete as u32) << 1
                | (f.mIsAvailable as u32) << 2
                | (f.mIsAllowed as u32) << 3
                | 16,
        );
    }
    r.0
}

/// The upgrade's record (EVAT, CVAP): its numeric block (mAreaEffectScale .. the conversion flags; no pointers), its
/// size first; 0 for no upgrade. mMediaCount and mButtonLoadCount count the presentation's media loads
/// (EEPlayer::LoadUnitClassMedia, SwapClassButtonMedia), which run when the loader gets to them: written as 0, so the
/// record carries simulation state only.
pub(crate) fn upgrade_record(u: P) -> Vec<u8> {
    if u == 0 {
        return 0u32.to_le_bytes().to_vec();
    }
    ee_sim::scenario::event::upgrade_bytes(crate::gamecpp::records::stats(u))
}

/// The player's record (EVAT, CVAP): the fields the effects change (population bonus, tribute fee, mBB44); -1 for no
/// player.
pub(crate) fn player_record(pl: P) -> Vec<u8> {
    let mut r = TbRecord::default();
    if pl == 0 {
        r.i32(-1);
    } else {
        // SAFETY: the live player's records
        let (rts, f) = (&*crate::gamecpp::records::pl_rts_mut(pl), &*crate::gamecpp::records::pl_fields_mut(pl));
        r.i32(rts.mPlayerID as i32);
        r.i32(f.mPopulationLimitBonus as i32);
        r.bytes(&f.mTributeFee.to_le_bytes());
        r.u32(f.mBB44 as u32);
    }
    r.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_keeps_empty_class_slots_and_owns_the_snapshot() {
        let mut world = ee_sim::World::new();
        let id = ee_sim::ids::ClassId::new(2);
        let mut class = ee_sim::world::UnitClass::new();
        class.fields.mTechnology = 42;
        world.unit_classes_mut().insert(id, class);
        let codes = class_technologies(&world);
        drop(world);
        assert_eq!(codes, [None, None, Some(42)]);
    }

    #[test]
    fn an_id_outside_the_tech_range_is_safe_without_a_lookup() {
        let mut visiting = BTreeSet::new();
        assert!(sum_costs_safe(0, -1, &mut visiting, &[]));
        assert!(sum_costs_safe(0, TC_NONE, &mut visiting, &[]));
    }

    #[test]
    fn the_checksum_of_one_entry_is_its_value() {
        let mut c = EeErrorChecksum::new(true);
        c.add(b"EETechTree", 0xdead_beef);
        assert_eq!(c.total(), 0xdead_beef);
    }
}
