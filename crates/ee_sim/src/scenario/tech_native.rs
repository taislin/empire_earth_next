//! The scenario hosts' tech tree statements answered in Rust (player/tech lane, round 3): the trees, epochs and
//! nodes are Rust records (ee_sim tech tree_objects.rs), so the reads and writes of their members, the lookups and the
//! walks the event, read and effect-run hosts made in C++ (EEEvent.cpp, EEScenarioHost.cpp, EESMEffect.cpp) are made
//! here before the C++ is asked. None: the C++ answers.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::scenario::event::{
    EE_SCENARIO_EV_IS_LATEST, EE_SCENARIO_EV_NODE_DELAY, EE_SCENARIO_EV_NODE_KIND, EE_SCENARIO_EV_NODE_UNIT_CLASS,
    EE_SCENARIO_EV_RESEARCH_NODE, EE_SCENARIO_EV_TREE_NODE, EE_SCENARIO_EV_TREE_SET_MEDIA, EE_SCENARIO_EV_UPGRADE,
};
use crate::scenario::host::EE_SCENARIO_READ_EPOCH;
use crate::scenario::read_compose::{
    EE_SCENARIO_RX_NODE_AVAILABLE, EE_SCENARIO_RX_NODE_MAKES_UNIT, EE_SCENARIO_RX_NODE_RESEARCHED,
    EE_SCENARIO_RX_NODE_SET_RESEARCHED, EE_SCENARIO_RX_TECH_NODE,
};
use crate::scenario::world_compose::*;
use crate::tech::nodes::{EeTechNodeOp, EeTechTreeOp};
use crate::tech::tree_objects as to;

/// The event host's statement `op` (EEEvent.cpp; `a` its arguments).
pub fn event(op: u32, a: &[i64; 4]) -> Option<i64> {
    let p = a[0] as usize;
    // a node statement's node (the event passes a live one)
    let node = || to::from_handle(a[0]).expect("a live tech node");
    let data_of = |n| to::with_node_data(n, |d| d.fields).expect("live node data");
    Some(match op {
        EE_SCENARIO_EV_TREE_NODE => to::handle(to::tree_get(to::player_tree(p), a[1] as i32)),
        EE_SCENARIO_EV_UPGRADE => crate::units::player_upgrades::at(p as u64, a[1] as usize) as i64,
        crate::scenario::event::EE_SCENARIO_EV_GET_UPGRADE => {
            crate::units::player_upgrades::at(p as u64, a[1] as i32 as usize) as i64
        }
        EE_SCENARIO_EV_NODE_UNIT_CLASS => data_of(node()).mUnitClass as i64,
        EE_SCENARIO_EV_NODE_KIND => data_of(node()).mKind as i64,
        EE_SCENARIO_EV_NODE_DELAY => to::with_node_mut(node(), |n| {
            let v = n.mResearchDelay;
            n.mResearchDelay = v.wrapping_add(1);
            v as i64
        }),
        EE_SCENARIO_EV_RESEARCH_NODE => to::walk_node(node(), EeTechNodeOp::Research, 0, false, 0) as i64,
        EE_SCENARIO_EV_TREE_SET_MEDIA => to::with_tree_mut(to::player_tree(p), |t| {
            t.mMediaID = a[1] as i32;
            t.mMediaID as i64
        }),
        EE_SCENARIO_EV_IS_LATEST => {
            let t = to::player_tree(p);
            let tid = crate::ids::TechTreeId::from_raw(t as u64)?;
            let host = crate::world::game_hooks::tech_host()?;
            i64::from(crate::tech::nodes::ee_tech_is_latest_effect(
                crate::tech::nodes::TechCtx(t),
                host,
                tid,
                a[1] as i32,
                a[2] as i32,
                a[3] as i32,
            ))
        }
        _ => return None,
    })
}

/// The host read `op` of player `a` (EEScenarioHost.cpp's `ee_scenariocpp_host_read`).
pub fn read(op: u32, a: i32) -> Option<i64> {
    match op {
        EE_SCENARIO_READ_EPOCH => {
            let p = if (0..17).contains(&a) { to::world_player(a as i64) } else { 0 };
            let t = crate::world::view::WorldRead::begin();
            Some(
                crate::world::tech_view::TechTreeView::of(&t, to::player_tree(p) as u64)
                    .map_or(0, |tt| tt.current_epoch()),
            )
        }
        _ => None,
    }
}

/// The world statement `op` (`args` its arguments; `effect_tech` the run's effect's technology) of the read and the
/// effect run hosts.
pub fn world(op: u32, args: &[i64], effect_tech: &mut dyn FnMut() -> i64) -> Option<i64> {
    let a0 = args.first().copied().unwrap_or(0);
    let data_of = |n| to::with_node_data(n, |d| d.fields).expect("live node data");
    // the tree's node of an id (the statements' trees have it)
    let get = |t: usize, id: i64| to::tree_get(t, id as i32).expect("the tree's tech node");
    // a node statement's node (the read passes a live one)
    let node = || to::from_handle(a0).expect("a live tech node");
    match op {
        EE_SCENARIO_RX_TECH_NODE => {
            let p = if (0..17).contains(&(a0 as i32)) { to::world_player(a0 as i32 as i64) } else { 0 };
            return Some(to::handle(to::tree_get(to::player_tree(p), args[1] as i32)));
        }
        EE_SCENARIO_RX_NODE_MAKES_UNIT => return Some(i64::from(data_of(node()).mMakesUnit)),
        EE_SCENARIO_RX_NODE_RESEARCHED => return Some(i64::from(to::with_node(node(), |n| n.mIsResearched))),
        EE_SCENARIO_RX_NODE_SET_RESEARCHED => {
            to::with_node_mut(node(), |n| n.mIsResearched = args[1] != 0);
            return Some(i64::from(args[1] != 0));
        }
        EE_SCENARIO_RX_NODE_AVAILABLE => {
            return Some(to::walk_node(node(), EeTechNodeOp::IsAvailable, 0, false, 0) as i64)
        }
        crate::scenario::ca_compose::EE_SCENARIO_WK_UPGRADE => {
            return Some(crate::units::player_upgrades::at(a0 as u64, args[1] as i32 as usize) as i64);
        }
        crate::scenario::ca_compose::EE_SCENARIO_WK_PLAYER_ID => {
            return Some(crate::units::rec::with_player(a0 as u64, |pl| pl.rts().get().mPlayerID as i64).unwrap_or(0));
        }
        crate::scenario::effect::EE_SCENARIO_WORLD_PLAYER_OBSERVER => {
            let p = to::world_player(a0 as u32 as i64) as u64;
            if p == 0 {
                return Some(0);
            }
            return Some(crate::units::rec::with_player(p, |pl| i64::from(pl.rts().get().mObserverMode)).unwrap_or(0));
        }
        EE_SCENARIO_WC_TECH_NODE | EE_SCENARIO_WC_TECH_KIND => {
            let tech =
                crate::units::rec::with_class(args[1] as u64, |c| c.unit_class().fields.mTechnology).unwrap_or(0);
            let n = to::tree_get(to::player_tree(to::world_player(a0 as i32 as i64)), tech);
            return Some(if op == EE_SCENARIO_WC_TECH_NODE {
                to::handle(n)
            } else {
                data_of(n.expect("the tree's tech node")).mKind as i64
            });
        }
        _ => {}
    }
    let tree_ops = [
        EE_SCENARIO_WX_TECH_MAKES_UNIT,
        EE_SCENARIO_WX_TECH_OBSOLETE,
        EE_SCENARIO_WX_TREE_END_EPOCH,
        EE_SCENARIO_WX_TREE_RESET_RANGE,
        EE_SCENARIO_WX_TECH_MAKE_AVAILABLE,
        EE_SCENARIO_WX_TECH_EPOCH_ZERO,
        EE_SCENARIO_WX_TECH_OBSOLETE_EPOCH,
        EE_SCENARIO_WX_TECH_SCEN_OBSOLETED,
        EE_SCENARIO_WX_TECH_SET_OBSOLETE,
        EE_SCENARIO_WX_TECH_MEDIA_LOADED,
        EE_SCENARIO_WX_TECH_KIND,
        EE_SCENARIO_WX_TREE_WONDERS_ZERO,
        EE_SCENARIO_WX_TECH_RESEARCH,
        EE_SCENARIO_WX_TECH_CLASS_EXISTS,
    ];
    if !tree_ops.contains(&op) {
        return None;
    }
    let t = to::player_tree(to::world_player(a0));
    match op {
        EE_SCENARIO_WX_TREE_END_EPOCH => return Some(to::with_tree_mut(t, |tr| tr.mEndEpoch as i64)),
        EE_SCENARIO_WX_TREE_WONDERS_ZERO => {
            to::with_tree_mut(t, |tr| tr.mEpochsBeforeWonders = 0);
            return Some(0);
        }
        _ => {}
    }
    let tech = effect_tech() as i32;
    let n = || get(t, tech as i64);
    Some(match op {
        EE_SCENARIO_WX_TECH_MAKES_UNIT => i64::from(data_of(n()).mMakesUnit),
        EE_SCENARIO_WX_TECH_OBSOLETE => {
            to::walk_tree(t, EeTechTreeOp::MakeObsolete, tech, 0, 0);
            0
        }
        EE_SCENARIO_WX_TREE_RESET_RANGE => {
            let start = to::with_tree_mut(t, |tr| tr.mStartEpoch);
            to::walk_tree(t, EeTechTreeOp::ResetEpochRange, start, tech, 0);
            0
        }
        EE_SCENARIO_WX_TECH_MAKE_AVAILABLE => {
            to::walk_node(n(), EeTechNodeOp::MakeAvailable, 0, false, 0);
            0
        }
        EE_SCENARIO_WX_TECH_EPOCH_ZERO => {
            to::with_node_mut(n(), |nd| nd.mEpoch = 0);
            0
        }
        EE_SCENARIO_WX_TECH_OBSOLETE_EPOCH => {
            let count = crate::tech::tech_ids::epoch_count() as i32;
            to::with_node_mut(n(), |nd| nd.mObsoleteEpoch = count);
            count as i64
        }
        EE_SCENARIO_WX_TECH_SCEN_OBSOLETED => {
            to::walk_node(n(), EeTechNodeOp::SetEditorObsoleted, 0, false, 0);
            0
        }
        EE_SCENARIO_WX_TECH_SET_OBSOLETE => {
            to::walk_node(n(), EeTechNodeOp::SetObsolete, 0, false, 0);
            0
        }
        EE_SCENARIO_WX_TECH_MEDIA_LOADED => {
            to::with_node_mut(n(), |nd| nd.mIsUnitMediaLoaded = true);
            1
        }
        EE_SCENARIO_WX_TECH_KIND => data_of(n()).mKind as i64,
        EE_SCENARIO_WX_TECH_CLASS_EXISTS => {
            let i = usize::try_from(data_of(n()).mUnitClass as i64).ok();
            i64::from(i.and_then(crate::world::unit_class::class_handle_at).is_some())
        }
        _ => {
            to::walk_tree(t, EeTechTreeOp::Research, tech, 0, 0);
            0
        }
    })
}
